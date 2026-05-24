#!/usr/bin/env python3
"""Merge the trained LoRA adapter into Gemma 4 E4B and export as GGUF.

Steps:
  1. Load base + adapter via Unsloth (handles the QLoRA merge correctly:
     dequantize base to 16-bit, fuse the adapter, save).
  2. Convert + quantize to Q4_K_M GGUF (Unsloth shells out to llama.cpp;
     it clones and builds llama.cpp on first run, ~5 min one-off cost).
  3. Write a Modelfile next to the GGUF so Ollama can ingest it.

The accompanying export-gguf.sh handles the final `ollama create` step.

Run via `./export-gguf.sh` (preferred) or:
    cd scripts/training && uv run --extra train python python/export_gguf.py
"""

from __future__ import annotations

import argparse
from pathlib import Path

from unsloth import FastModel

REPO_ROOT = Path(__file__).resolve().parents[3]
TRAINING_DIR = REPO_ROOT / "scripts" / "training"

MODELFILE_TEMPLATE = """\
FROM ./{gguf_filename}
RENDERER gemma4
PARSER gemma4
PARAMETER temperature 1
PARAMETER top_p 0.95
PARAMETER top_k 64
"""


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--adapter", type=Path,
                   default=TRAINING_DIR / "adapters" / "cklang-e4b",
                   help="Adapter directory saved by train.py.")
    p.add_argument("--out-dir", type=Path,
                   default=TRAINING_DIR / "merged",
                   help="Destination for merged safetensors + GGUF + Modelfile.")
    p.add_argument("--quant", default="q4_k_m",
                   help="GGUF quantization (matches Ollama's gemma4:e4b default).")
    return p.parse_args()


def main() -> int:
    args = parse_args()
    if not args.adapter.exists():
        raise SystemExit(f"adapter not found: {args.adapter} — run train.sh first.")

    # Load in 16-bit (dequantize the BnB-4bit base on the fly) so Unsloth's
    # `save_pretrained_gguf` can run its merged_16bit path. Loading in 4-bit
    # produces a silently-empty merged/ dir because the hardcoded merge_16bit
    # path can't materialize 16-bit weights from BnB-4bit storage.
    model, tokenizer = FastModel.from_pretrained(
        model_name=str(args.adapter),
        max_seq_length=2048,
        load_in_4bit=False,
        load_in_16bit=True,
        dtype=None,
    )

    args.out_dir.mkdir(parents=True, exist_ok=True)

    model.save_pretrained_gguf(
        str(args.out_dir),
        tokenizer,
        quantization_method=args.quant,
    )

    candidates = sorted(args.out_dir.glob("*.gguf"))
    if not candidates:
        raise SystemExit(f"no GGUF produced under {args.out_dir}")
    gguf_path = candidates[-1]

    modelfile = args.out_dir / "Modelfile"
    modelfile.write_text(MODELFILE_TEMPLATE.format(gguf_filename=gguf_path.name))

    print(f"\nGGUF written -> {gguf_path}")
    print(f"Modelfile    -> {modelfile}")
    print("\nNext: ollama create cklang-gemma:dev -f " + str(modelfile))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
