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

# Force the classic resumable HTTPS/CDN download path and disable HF's Xet
# backend BEFORE any huggingface_hub/unsloth import (the toggle is read at
# import time). Xet opens ~96 parallel connections to a content-addressed CAS;
# behind a VPN/NAT that connection storm degrades ("success ratio below
# threshold (connection struggling)") and then hangs with no timeout, freezing
# the 16-bit base download mid-stream. The single-stream CDN path is slower but
# robust. setdefault so `HF_HUB_DISABLE_XET=0 ./export-gguf.sh` can re-enable it.
import os
os.environ.setdefault("HF_HUB_DISABLE_XET", "1")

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
    p.add_argument("--base-16bit", default="unsloth/gemma-4-E4B-it",
                   help="Ungated 16-bit base to fuse the LoRA delta onto. The "
                        "adapter was QLoRA-trained on the bnb-4bit copy of this "
                        "model; a 16-bit GGUF merge must run against the clean "
                        "16-bit weights, not the nf4 ones.")
    return p.parse_args()


def main() -> int:
    args = parse_args()
    if not args.adapter.exists():
        raise SystemExit(f"adapter not found: {args.adapter} — run train.sh first.")

    # Load just to host the adapter object. The in-memory base weights are
    # irrelevant to the merge below: Unsloth's `merge_and_overwrite_lora`
    # RE-FETCHES the base from `model.config._name_or_path` and fuses the LoRA
    # delta onto those weights. The local checkpoint is bnb-4bit, so loading is
    # cheap and cached.
    model, tokenizer = FastModel.from_pretrained(
        model_name=str(args.adapter),
        max_seq_length=2048,
        load_in_4bit=False,
        load_in_16bit=True,
        dtype=None,
    )

    # Re-point the resolved base at the ungated 16-bit repo. Without this, the
    # merge resolves to the local nf4 checkpoint and Unsloth bails out of the
    # 16-bit merge path (unsloth_zoo/saving_utils.py: `if base_model_is_quantized
    # and quant_type in {"nf4","fp4"} and save_method == "merged_16bit": return
    # None`), silently leaving merged/ empty so the GGUF step crashes on a
    # missing config.json. Setting the name makes determine_base_model_source
    # pick the HF unquantized base and download + fuse onto clean 16-bit weights.
    model.config._name_or_path = args.base_16bit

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
