//! Téléchargement des modèles : reprise après coupure, empreinte vérifiée,
//! installation atomique (jamais de dossier à moitié extrait).

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};

use crate::registry::{Model, RETIRED};

/// Avancement : octets reçus, octets attendus (0 = inconnu), extraction en cours.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64, bool);

/// Supprime un modèle. Il disparaît d'un coup : une suppression interrompue ne
/// laisse pas un dossier incomplet qui passerait pour installé.
pub fn remove(model: &Model, models: &Path) -> Result<()> {
    let trash = models.join(format!(".{}.suppression", model.key));
    discard(&trash)?;
    fs::rename(models.join(model.path), &trash).with_context(|| format!("suppression de « {} »", model.label))?;
    discard(&trash)
}

fn discard(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(_) => Ok(()),
        // Un lien vers un dossier : on retire le lien, pas ce qu'il désigne.
        Ok(m) if m.is_dir() => Ok(fs::remove_dir_all(path)?),
        Ok(_) => Ok(fs::remove_file(path)?),
    }
}

/// Sans nouvelles du serveur depuis ce délai, on reprend la connexion.
const STALL: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 2000 });
/// Échecs de suite sans rien recevoir avant d'abandonner.
const TRIES: u32 = 4;
/// Vécu : sherpa-onnx republie parfois un modèle sous le même nom.
const REFUSED: &str = "le serveur refuse ce fichier";
const DAMAGED: &str = "fichier abîmé (empreinte incorrecte)";
const REPLACED: &str = "ce fichier a été remplacé par son éditeur, mets IA Vocal à jour";

pub fn install(model: &Model, models: &Path, cancelled: &dyn Fn() -> bool, progress: Progress) -> Result<()> {
    let target = models.join(model.path);
    if target.exists() {
        return Ok(());
    }
    let parent = target.parent().context("chemin de modèle invalide")?;
    fs::create_dir_all(parent)?;
    let part = models.join(format!(".{}.part", model.key));
    fetch(model, &part, cancelled, progress).with_context(|| format!("« {} » non téléchargé", model.label))?;
    if !model.is_archive() {
        fs::rename(&part, &target)?;
        return Ok(());
    }
    progress(model.size, model.size, true);
    let tmp = models.join(format!(".{}.extraction", model.key));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    // `unpack` refuse les chemins qui sortent du dossier.
    tar::Archive::new(bzip2::read::MultiBzDecoder::new(File::open(&part)?))
        .unpack(&tmp)
        .with_context(|| format!("extraction de « {} »", model.label))?;
    let name = target.file_name().context("chemin de modèle invalide")?;
    ensure!(tmp.join(name).is_dir(), "archive inattendue pour « {} »", model.label);
    fs::rename(tmp.join(name), &target)?;
    fs::remove_dir_all(&tmp)?;
    fs::remove_file(&part)?;
    for (_, old) in RETIRED.iter().filter(|(key, _)| *key == model.key) {
        let old = models.join(old);
        if old.is_dir() {
            fs::remove_dir_all(&old)?;
        }
    }
    Ok(())
}

/// L'échec d'un téléchargement en clair ; le détail technique va au journal.
pub fn explain(e: &anyhow::Error) -> String {
    use std::io::ErrorKind;
    let text = format!("{e:#}");
    let io = e.chain().find_map(|c| match c.downcast_ref::<ureq::Error>() {
        Some(ureq::Error::Io(io)) => Some(io.kind()),
        _ => c.downcast_ref::<std::io::Error>().map(|io| io.kind()),
    });
    if text.contains(REPLACED) {
        "Un fichier a changé chez son éditeur : mets IA Vocal à jour.".into()
    } else if text.contains(DAMAGED) {
        "Un fichier est arrivé abîmé. Relance le téléchargement.".into()
    } else if matches!(io, Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded)) {
        "Plus assez de place sur l'appareil. Libère de l'espace, puis reprends.".into()
    } else if text.contains(REFUSED) {
        "Le serveur ne donne pas ce fichier pour l'instant. Réessaie plus tard.".into()
    } else if matches!(io, Some(ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem)) {
        "IA Vocal n'a pas le droit d'écrire dans son dossier de modèles.".into()
    } else {
        "Connexion Internet interrompue. Reprends quand elle est revenue.".into()
    }
}

fn fetch(model: &Model, part: &Path, cancelled: &dyn Fn() -> bool, progress: Progress) -> Result<()> {
    let mut tries = 0;
    loop {
        let have = size_of(part);
        if model.size > 0 && have >= model.size {
            break;
        }
        match receive(model, part, have, cancelled, progress) {
            Ok(()) => break,
            Err(e) => {
                // Une coupure ne coûte rien tant que le fichier avance.
                tries = if size_of(part) > have { 0 } else { tries + 1 };
                let status = match e.downcast_ref() {
                    Some(ureq::Error::StatusCode(code)) => *code,
                    _ => 0,
                };
                // 416 : le serveur a moins d'octets que ce qu'on a déjà.
                if status == 416 || e.to_string() == REPLACED {
                    let _ = fs::remove_file(part);
                    bail!(REPLACED);
                }
                if (400..500).contains(&status) {
                    bail!("{REFUSED} ({e})");
                }
                if cancelled() || tries >= TRIES {
                    return Err(e);
                }
                log::warn!("« {} » : {e:#}, je reprends", model.label);
                std::thread::sleep(PAUSE);
            }
        }
    }
    check(model, part)
}

fn size_of(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

/// Reçoit la suite du fichier. La lecture se fait dans un autre fil : une
/// connexion figée ne bloque ni l'annulation ni la reprise.
fn receive(model: &Model, part: &Path, have: u64, cancelled: &dyn Fn() -> bool, progress: Progress) -> Result<()> {
    let (tx, rx) = crossbeam_channel::bounded::<Result<(bool, Vec<u8>)>>(16);
    let (url, size) = (model.full_url(), model.size);
    std::thread::Builder::new().name("reseau".into()).spawn(move || {
        let read = || -> Result<()> {
            let mut request = ureq::get(url);
            if have > 0 {
                request = request.header("Range", format!("bytes={have}-"));
            }
            let mut response = request.call()?;
            let resumed = response.status() == 206;
            // Le savoir tout de suite, pas après des centaines de Mo.
            let whole = response.body().content_length().map(|n| n + if resumed { have } else { 0 });
            ensure!(whole.is_none_or(|n| n == size), REPLACED);
            let mut reader = response.body_mut().as_reader();
            loop {
                let mut buf = vec![0u8; 1 << 16];
                let n = reader.read(&mut buf)?;
                buf.truncate(n);
                if tx.send(Ok((resumed, buf))).is_err() || n == 0 {
                    return Ok(());
                }
            }
        };
        if let Err(e) = read() {
            let _ = tx.send(Err(e));
        }
    })?;
    let mut file: Option<File> = None;
    let (mut done, mut shown) = (0, 0);
    let mut heard = Instant::now();
    loop {
        if cancelled() {
            bail!("annulé"); // le fichier .part reste : la reprise repart de là
        }
        let (resumed, data) = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(message) => message?,
            Err(_) if heard.elapsed() < STALL => continue,
            Err(_) => bail!("le serveur ne répond plus"),
        };
        heard = Instant::now();
        let file = match &mut file {
            Some(f) => f,
            None => {
                done = if resumed { have } else { 0 };
                let mut open = OpenOptions::new();
                file.insert(open.create(true).write(true).append(resumed).truncate(!resumed).open(part)?)
            }
        };
        if data.is_empty() {
            file.sync_all()?;
            ensure!(done >= model.size, "connexion coupée");
            return Ok(());
        }
        file.write_all(&data)?;
        done += data.len() as u64;
        if done - shown >= 1 << 20 {
            shown = done;
            progress(done, model.size, false);
        }
    }
}

/// Un fichier abîmé est effacé : la reprise repartirait d'une mauvaise base.
fn check(model: &Model, part: &Path) -> Result<()> {
    if model.sha256.is_empty() {
        log::warn!("pas d'empreinte connue pour « {} »", model.label);
        return Ok(());
    }
    let mut hash = Sha256::new();
    std::io::copy(&mut File::open(part)?, &mut hash)?;
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != model.sha256 {
        fs::remove_file(part)?;
        bail!(DAMAGED);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    enum Fault {
        None,
        /// Coupe chaque réponse après tant d'octets.
        Cut(usize),
        /// Envoie tant d'octets puis se tait.
        Freeze(usize),
    }

    /// Serveur qui sert `data` et comprend `Range` ; rend l'adresse et le nombre de requêtes.
    fn serve(data: Vec<u8>, fault: Fault) -> (&'static str, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/modele", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let count = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                count.fetch_add(1, Ordering::Relaxed);
                let mut from = 0;
                for line in BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok) {
                    if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
                        from = range.trim_end_matches('-').parse().unwrap();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                let body = &data[from..];
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n", body.len());
                let n = match fault {
                    Fault::None => body.len(),
                    Fault::Cut(n) | Fault::Freeze(n) => n.min(body.len()),
                };
                let _ = stream.write_all(&body[..n]);
                if let Fault::Freeze(_) = fault {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(20));
                        drop(stream);
                    });
                }
            }
        });
        (Box::leak(url.into_boxed_str()), hits)
    }

    fn hash(data: &[u8]) -> &'static str {
        let hex: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        Box::leak(hex.into_boxed_str())
    }

    fn model(path: &'static str, url: &'static str, data: &[u8]) -> Model {
        Model { key: "essai", label: "Essai", path, url, size: data.len() as u64, sha256: hash(data), license: "" }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ia-vocal-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_cut_download_resumes() {
        let data: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let (url, hits) = serve(data.clone(), Fault::Cut(70_000));
        let dir = folder("coupure");
        install(&model("m.onnx", url, &data), &dir, &|| false, &mut |_, _, _| {}).unwrap();
        assert!(fs::read(dir.join("m.onnx")).unwrap() == data);
        assert_eq!(hits.load(Ordering::Relaxed), 5);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn removing_spares_what_a_link_points_to() {
        let dir = folder("suppression");
        fs::create_dir_all(dir.join("original")).unwrap();
        fs::write(dir.join("original/m.onnx"), b"x").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("original"), dir.join("lien")).unwrap();
            remove(&model("lien", "", b""), &dir).unwrap();
            assert!(dir.join("original/m.onnx").exists());
        }
        remove(&model("original", "", b""), &dir).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn network_failures_are_explained_in_plain_words() {
        let dir = folder("sans-reseau");
        let error = install(&model("m.onnx", "http://nulle-part.invalid/m", &[1; 10]), &dir, &|| false, &mut |_, _, _| {});
        assert!(explain(&error.unwrap_err()).starts_with("Connexion Internet"));
        let full = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::StorageFull)).context("« X » non téléchargé");
        assert!(explain(&full).contains("place"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let (url, _) = serve(vec![1; 1000], Fault::None);
        let dir = folder("abime");
        let error = install(&model("m.onnx", url, &[2; 1000]), &dir, &|| false, &mut |_, _, _| {}).unwrap_err();
        assert!(explain(&error).contains("abîmé"), "{error:#}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_replaced_file_is_noticed_at_once() {
        let (url, hits) = serve(vec![1; 200_000], Fault::None);
        for size in [100_000, 300_000] {
            let dir = folder("remplace");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(".essai.part"), vec![1; 50_000]).unwrap();
            let error = install(&model("m.onnx", url, &vec![1; size]), &dir, &|| false, &mut |_, _, _| {}).unwrap_err();
            assert!(explain(&error).contains("mets IA Vocal à jour"), "{error:#}");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
            fs::remove_dir_all(dir).unwrap();
        }
        assert_eq!(hits.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn cancelling_works_on_a_frozen_connection_and_keeps_the_data() {
        let data = vec![3; 200_000];
        let (url, _) = serve(data.clone(), Fault::Freeze(100_000));
        let dir = folder("fige");
        let start = Instant::now();
        let stop = || start.elapsed() > Duration::from_millis(500);
        assert!(install(&model("m.onnx", url, &data), &dir, &stop, &mut |_, _, _| {}).is_err());
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(size_of(&dir.join(".essai.part")) > 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn archives_are_unpacked_whole() {
        let mut tar = tar::Builder::new(bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast()));
        let mut header = tar::Header::new_gnu();
        header.set_size(5);
        header.set_mode(0o644);
        tar.append_data(&mut header, "voix/tokens.txt", &b"a b c"[..]).unwrap();
        let data = tar.into_inner().unwrap().finish().unwrap();
        let (url, _) = serve(data.clone(), Fault::None);
        let url = Box::leak(format!("{url}.tar.bz2").into_boxed_str());
        let dir = folder("archive");
        install(&model("tts/voix", url, &data), &dir, &|| false, &mut |_, _, _| {}).unwrap();
        assert_eq!(fs::read(dir.join("tts/voix/tokens.txt")).unwrap(), b"a b c");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1); // ni .part ni .extraction
        fs::remove_dir_all(dir).unwrap();
    }
}
