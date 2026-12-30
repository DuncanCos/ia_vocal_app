# /// script
# requires-python = "==3.12.*"
# dependencies = ["torch<2.15", "transformers>=4.56,<5", "onnx", "onnxruntime==1.28.*", "sentencepiece", "numpy", "sacremoses", "onnxscript"]
# [[tool.uv.index]]
# name = "pytorch-cpu"
# url = "https://download.pytorch.org/whl/cpu"
# explicit = true
# [tool.uv.sources]
# torch = { index = "pytorch-cpu" }
# ///
"""Exporte OPUS-MT (Marian) en ONNX int8 pour le moteur Rust.

    uv run tools/export_marian.py [fr-en en-fr fr-ru ru-fr fr-de de-fr tc-big-itc-itc] [--out models/trad]

Pourquoi un export maison : dans les ONNX publiés (Xenova), la table de
vocabulaire partagée est reconvertie en flottants à chaque mot (~10 ms par mot,
80 % du temps). Ici :
  encoder.onnx  phrase source -> clés / valeurs d'attention croisée
  decoder.onnx  un mot + caches -> mot suivant (argmax dans le graphe) + cache
Les deux graphes prennent des lots de taille 1.
"""
import argparse, json, math, shutil, tempfile
from pathlib import Path
import numpy as np, onnx, torch
from huggingface_hub import hf_hub_download
from onnxruntime.quantization import QuantType, quantize_dynamic
from torch import nn
from transformers import MarianMTModel


class Attention(nn.Module):
    """Attention de Marian ; clés / valeurs calculées à part pour le cache."""
    def __init__(self, a):
        super().__init__()
        self.q, self.k, self.v, self.o, self.h = a.q_proj, a.k_proj, a.v_proj, a.out_proj, a.num_heads

    def split(self, x):
        return x.reshape(1, -1, self.h, x.shape[-1] // self.h).transpose(1, 2)

    def keys(self, x):
        return self.split(self.k(x)), self.split(self.v(x))

    def forward(self, x, k, v):
        q = self.split(self.q(x))
        w = torch.softmax(q @ k.transpose(2, 3) / math.sqrt(q.shape[-1]), -1)
        return self.o((w @ v).transpose(1, 2).reshape(1, -1, x.shape[-1]))


class Encoder(nn.Module):
    def __init__(self, m):
        super().__init__()
        e = m.model.encoder
        self.emb, self.scale = nn.Embedding.from_pretrained(e.embed_tokens.weight.detach().clone()), e.embed_scale
        self.register_buffer("pos", e.embed_positions.weight.detach().clone())
        self.layers = e.layers
        self.att = nn.ModuleList(Attention(l.self_attn) for l in e.layers)
        self.cross = nn.ModuleList(Attention(l.encoder_attn) for l in m.model.decoder.layers)

    def forward(self, ids):
        x = self.emb(ids) * self.scale + self.pos[: ids.shape[1]]
        for l, a in zip(self.layers, self.att):
            x = l.self_attn_layer_norm(x + a(x, *a.keys(x)))
            x = l.final_layer_norm(x + l.fc2(l.activation_fn(l.fc1(x))))
        return torch.cat([t for a in self.cross for t in a.keys(x)])   # [2 x couches, têtes, n, d]


class Decoder(nn.Module):
    def __init__(self, m, pad):
        super().__init__()
        d = m.model.decoder
        self.emb, self.scale = nn.Embedding.from_pretrained(d.embed_tokens.weight.detach().clone()), d.embed_scale
        self.register_buffer("pos", d.embed_positions.weight.detach().clone())
        self.layers = d.layers
        self.att = nn.ModuleList(Attention(l.self_attn) for l in d.layers)
        self.cross = nn.ModuleList(Attention(l.encoder_attn) for l in d.layers)
        # Table transposée : sinon l'export la confond avec celle d'entrée (mêmes
        # valeurs), le produit n'a plus de poids constants et reste en flottants.
        self.register_buffer("head", m.lm_head.weight.detach().T.contiguous().clone())
        bias = m.final_logits_bias[0].detach().clone()
        bias[pad] = -1e9                       # Marian ne doit jamais produire <pad>
        self.register_buffer("bias", bias)

    def forward(self, token, cross, past):
        x = self.emb(token) * self.scale + self.pos[past.shape[2]: past.shape[2] + 1]
        cache = []
        for i, l in enumerate(self.layers):
            k, v = self.att[i].keys(x)
            k, v = torch.cat([past[2 * i: 2 * i + 1], k], 2), torch.cat([past[2 * i + 1: 2 * i + 2], v], 2)
            cache += [k, v]
            x = l.self_attn_layer_norm(x + self.att[i](x, k, v))
            x = l.encoder_attn_layer_norm(x + self.cross[i](x, cross[2 * i: 2 * i + 1], cross[2 * i + 1: 2 * i + 2]))
            x = l.final_layer_norm(x + l.fc2(l.activation_fn(l.fc1(x))))
        return (x[:, -1] @ self.head + self.bias).argmax(-1, keepdim=True), torch.cat(cache)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("pairs", nargs="*", default=["fr-en", "en-fr", "fr-ru", "ru-fr", "fr-de", "de-fr", "tc-big-itc-itc"])
    p.add_argument("--out", default="models/trad")
    p.add_argument("--weights", choices=["s8", "u8"], default="s8")
    a = p.parse_args()
    for pair in a.pairs:
        repo, out = f"Helsinki-NLP/opus-mt-{pair}", Path(a.out) / f"opus-mt-{pair}"
        out.mkdir(parents=True, exist_ok=True)
        try:
            m = MarianMTModel.from_pretrained(repo, use_safetensors=True).eval()
        except OSError:
            # Ancien format (fr-de, de-fr) : on n'en lit que les poids, sans exécuter le
            # code qu'il pourrait contenir. torch 2.15 ne sait plus le faire, d'où « <2.15 ».
            m = MarianMTModel.from_pretrained(repo, use_safetensors=False, weights_only=True).eval()
        c = m.config
        ids = torch.arange(100, 109)[None]
        enc, dec = Encoder(m).eval(), Decoder(m, c.pad_token_id).eval()
        with torch.no_grad(), tempfile.TemporaryDirectory() as tmp:
            cross = enc(ids)
            past = torch.randn(2 * c.decoder_layers, c.decoder_attention_heads, 3, c.d_model // c.decoder_attention_heads)
            kw = dict(opset_version=17, dynamo=False, do_constant_folding=True)
            torch.onnx.export(enc, (ids,), f"{tmp}/encoder.onnx", input_names=["ids"], output_names=["cross"],
                              dynamic_axes={"ids": {1: "n"}, "cross": {2: "n"}}, **kw)
            torch.onnx.export(dec, (ids[:, :1], cross, past), f"{tmp}/decoder.onnx", input_names=["token", "cross", "past"],
                              output_names=["next", "cache"],
                              dynamic_axes={"cross": {2: "n"}, "past": {2: "t"}, "cache": {2: "t1"}}, **kw)
            for f in ("encoder", "decoder"):
                quantize_dynamic(f"{tmp}/{f}.onnx", out / f"{f}.onnx", per_channel=True,
                                 weight_type=QuantType.QInt8 if a.weights == "s8" else QuantType.QUInt8,
                                 op_types_to_quantize=["MatMul", "Gemm", "Gather"],
                                 extra_options={"MatMulConstBOnly": True})
        for f in ("source.spm", "target.spm", "vocab.json"):
            shutil.copy(hf_hub_download(repo, f), out / f)
        (out / "config.json").write_text(json.dumps({
            "source": repo, "license": "CC-BY-4.0" if "tc-big" in pair else "Apache-2.0", "layers": c.decoder_layers, "heads": c.decoder_attention_heads,
            "head_dim": c.d_model // c.decoder_attention_heads, "eos": c.eos_token_id, "start": c.decoder_start_token_id,
            "max_length": c.max_position_embeddings}, indent=1) + "\n")
        print(pair, {f.name: round(f.stat().st_size / 1e6, 1) for f in sorted(out.iterdir())}, flush=True)


if __name__ == "__main__":
    main()
