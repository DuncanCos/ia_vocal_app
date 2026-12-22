"""Références de la version Python (CTranslate2).

À lancer depuis le dépôt ia_vocal :
    uv run python ../ia_vocal_app/tests/reference.py
Écrit tests/data/ref.<paire>.txt.
"""
import statistics, sys, time
from pathlib import Path
sys.path.insert(0, ".")
from config import load_config
from translation import Translator

DATA = Path(__file__).parent / "data"
src = {"fr-en": "fr", "fr-ru": "fr", "en-fr": "ref.fr-en", "ru-fr": "ref.fr-ru"}
for pair, name in src.items():
    lines = (DATA / f"{name}.txt").read_text("utf-8").splitlines()
    tr = Translator(load_config().translation, f"models/ct2/opus-mt-{pair}")
    tr.warmup()
    out, times = [], []
    for line in lines:
        t = time.perf_counter(); out.append(tr.translate(line)); times.append((time.perf_counter() - t) * 1000)
    (DATA / f"ref.{pair}.txt").write_text("\n".join(out) + "\n", "utf-8")
    print(pair, f"médiane {statistics.median(times):.0f} ms, max {max(times):.0f} ms")
