# IA Vocal

Parle en français : Discord, les jeux et les appels entendent de l'anglais, de l'espagnol, de l'allemand, de l'italien, du portugais ou du russe, environ une demi-seconde après la fin de ta phrase. Dans l'autre sens, IA Vocal écoute une application et affiche ce qu'on dit en sous-titres français, une couleur par voix, par-dessus toutes les fenêtres.

Tout tourne sur l'appareil, sans carte graphique. Rien n'est envoyé en ligne ; Internet ne sert qu'à télécharger les modèles, une fois.

## Installer

Télécharger : **[ia-vocal.dunkan.xyz](https://ia-vocal.dunkan.xyz)** (page dans `site/`, fichiers dans les [versions](https://github.com/DuncanCos/ia_vocal_app/releases) du dépôt).

| Système | Fichier | À savoir |
|---|---|---|
| Windows 10/11 | `ia-vocal_x.y.z_x64-setup.exe` | Installe aussi [VB-CABLE](https://vb-audio.com/Cable/), le micro virtuel, puis redémarre. |
| Fedora, openSUSE | `.rpm` | Le micro virtuel est créé tout seul (PipeWire ou PulseAudio). |
| Autres Linux | `.AppImage` ou `.deb` | Pareil. |
| Android 9 et après | `ia-vocal_x.y.z_arm64.apk` | Conversation face à face ; ne traduit ni les appels ni Discord. |

Au premier lancement, l'application propose un préréglage et télécharge ses modèles. Pour traduire sa voix en anglais :

| Préréglage | À télécharger | Mémoire | Attente avant le son | Mots mal reconnus |
|---|---|---|---|---|
| Équilibré | 910 Mo | 1,3 Go | 0,42 s | 3,4 % |
| Réactif | 1,1 Go | 1,9 Go | 0,19 s | 7,8 % |
| Léger | 300 Mo | 0,6 Go | 0,24 s | 5,2 % |

(20 phrases courantes de synthèse, Ryzen 5 7640U ; mémoire du moteur seul, la fenêtre ajoute environ 0,1 Go.) L'écoute en anglais ajoute environ 150 Mo avec « Équilibré » ; écouter plusieurs langues à la fois, ou du russe, demande aussi Parakeet (488 Mo). « Stockage », dans les réglages, montre tout ce qui existe : on télécharge ou supprime ce qu'on veut. Dans Discord, choisis ensuite le micro « IA Vocal (micro virtuel) », ou « CABLE Output » sous Windows.

Touche pour parler, sous Linux : lire une touche en arrière-plan demande d'être dans le groupe `input` (`sudo usermod -aG input $USER`, puis rouvrir la session).

## Construire

Il faut Rust, Node 24 et, sous Linux, les en-têtes de WebKitGTK 4.1, libappindicator et libpulse.

```bash
npm ci
npx tauri dev                       # l'application, rechargée à chaque changement
npx tauri build                     # les installateurs, dans target/release/bundle
npm run dev                         # l'interface seule, dans un navigateur, avec des données factices
cargo run --release -p ia-vocal-cli -- --help
```

Toujours avec `--release` : sans optimisation, tout est dix fois trop lent.

### Android

Il faut le SDK, le NDK, `rustup target add aarch64-linux-android` et un JDK complet (celui d'Android Studio convient). Sur le téléphone, l'écran est partagé en deux : ma moitié, et celle de la personne en face, retournée vers elle.

```bash
export ANDROID_HOME=~/Android/Sdk NDK_HOME=~/Android/Sdk/ndk/29.0.14206865 JAVA_HOME=…/android-studio/jbr
npx tauri android build --apk --target aarch64   # x86_64 pour l'émulateur ; APK à signer avec apksigner
```

## Vérifier

```bash
cargo test --release --workspace
# Linux, avec un serveur son (périphériques temporaires, rien ne s'entend) :
IAV_MODELS=$PWD/models cargo test --release -p ia-vocal-audio -- --include-ignored --test-threads=1
# Un WAV de bout en bout, avec les temps de chaque étape :
cargo run --release -p ia-vocal-cli -- offline phrase.wav --output sortie.wav
```

## Licence

GPL-3.0-or-later. Les voix Piper (toutes les langues sauf l'anglais) et Inflect passent par espeak-ng, lui-même sous GPL. Les modèles ont chacun leur licence, visible dans Réglages, « Stockage » : la voix Ruslan est réservée à un usage non commercial, et celle de la voix Irina n'est pas connue.
