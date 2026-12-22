"""Fabrique des WAV d'essai avec Kokoro (depuis le dépôt ia_vocal) :
    uv run python ../ia_vocal_app/tests/make_audio.py <dossier>
fr40.wav : 40 phrases françaises ; en40.wav : leurs traductions, 3 voix qui alternent."""
import sys, wave
from pathlib import Path
import numpy as np, sherpa_onnx as so
DATA, OUT = Path(__file__).parent / "data", Path(sys.argv[1])
d = "models/kokoro-multi-lang-v1_0/"
for name, lang, sids, lines in (("fr40", "fr", [30], "fr.txt"), ("en40", "en-us", [3, 11, 21], "ref.fr-en.txt")):
    m = so.OfflineTtsModelConfig(num_threads=5, kokoro=so.OfflineTtsKokoroModelConfig(
        model=d + "model.onnx", voices=d + "voices.bin", tokens=d + "tokens.txt", data_dir=d + "espeak-ng-data",
        lexicon="" if lang == "fr" else d + "lexicon-us-en.txt", lang=lang))
    tts, out = so.OfflineTts(so.OfflineTtsConfig(model=m, max_num_sentences=1)), []
    for i, line in enumerate((DATA / lines).read_text("utf-8").splitlines()):
        a = tts.generate(line, sid=sids[i % len(sids)], speed=1.0)
        out += [np.asarray(a.samples, np.float32), np.zeros(int(0.9 * a.sample_rate), np.float32)]
    pcm = (np.clip(np.concatenate(out), -1, 1) * 32767).astype(np.int16)
    with wave.open(str(OUT / f"{name}.wav"), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(a.sample_rate); w.writeframes(pcm.tobytes())
    print(name, len(pcm) / a.sample_rate, "s")
