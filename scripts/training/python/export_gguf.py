#!/usr/bin/env python3
"""Merge the trained LoRA adapter into Gemma 4 E4B and export as GGUF.

Steps:
  1. Fuse the LoRA adapter into the 16-bit base (`save_pretrained_merged`),
     writing a plain 16-bit HF checkpoint to merged/.
  2. Convert merged/ -> bf16 GGUF with llama.cpp's STOCK convert_hf_to_gguf.py,
     then quantize bf16 -> Q4_K_M with llama-quantize. We drive these tools
     ourselves rather than via `save_pretrained_gguf`: Unsloth drops a newer
     `unsloth_convert_hf_to_gguf.py` (which passes `fp8_as_q8`) on top of an
     older llama.cpp clone whose `ModelBase.__init__` rejects that kwarg, so its
     bundled converter dies with a TypeError. The clone's own stock converter is
     self-consistent and works.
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
import subprocess
import sys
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
    p.add_argument("--name", default="cklang-gemma-e4b",
                   help="Stem for the emitted GGUF files.")
    p.add_argument("--base-16bit", default="unsloth/gemma-4-E4B-it",
                   help="Ungated 16-bit base to fuse the LoRA delta onto. The "
                        "adapter was QLoRA-trained on the bnb-4bit copy of this "
                        "model; a 16-bit GGUF merge must run against the clean "
                        "16-bit weights, not the nf4 ones.")
    p.add_argument("--keep-bf16", action="store_true",
                   help="Keep the ~15GB bf16 GGUF intermediate (default: delete "
                        "it after quantizing to save disk).")
    return p.parse_args()


def merge_to_16bit(args: argparse.Namespace) -> None:
    """Fuse the adapter into clean 16-bit base weights, writing merged/."""
    # Load just to host the adapter object. The in-memory base weights are
    # irrelevant to the merge: Unsloth's `merge_and_overwrite_lora` RE-FETCHES
    # the base from `model.config._name_or_path` and fuses the LoRA delta onto
    # those weights. The local checkpoint is bnb-4bit, so loading is cheap.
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
    # None`), silently leaving merged/ empty. Setting the name makes
    # determine_base_model_source pick the HF unquantized base and download +
    # fuse onto clean 16-bit weights.
    model.config._name_or_path = args.base_16bit

    args.out_dir.mkdir(parents=True, exist_ok=True)
    model.save_pretrained_merged(str(args.out_dir), tokenizer,
                                 save_method="merged_16bit")

    # Release VRAM before the (CPU-bound) GGUF conversion.
    del model
    import gc
    gc.collect()
    try:
        import torch
        torch.cuda.empty_cache()
    except Exception:
        pass


def convert_to_gguf(args: argparse.Namespace) -> Path:
    """merged/ -> bf16 GGUF -> quantized GGUF, via llama.cpp's stock tools."""
    # unsloth_zoo must be imported after unsloth (done above). check_llama_cpp
    # returns (quantizer_bin, stock_converter_py) — the converter it picks is
    # `convert_hf_to_gguf.py`, NOT the broken `unsloth_convert_hf_to_gguf.py`.
    from unsloth_zoo.llama_cpp import check_llama_cpp, install_llama_cpp

    try:
        quantizer, converter = check_llama_cpp()
    except Exception:
        print("Unsloth: llama.cpp not found — cloning + building (one-off)...")
        install_llama_cpp(gpu_support=False)
        quantizer, converter = check_llama_cpp()

    bf16 = args.out_dir / f"{args.name}.BF16.gguf"
    quant_gguf = args.out_dir / f"{args.name}.{args.quant.upper()}.gguf"

    print(f"\n[1/2] Converting merged/ -> bf16 GGUF ({bf16.name})")
    subprocess.run([sys.executable, converter, str(args.out_dir),
                    "--outfile", str(bf16), "--outtype", "bf16"], check=True)

    print(f"\n[2/2] Quantizing bf16 -> {args.quant} ({quant_gguf.name})")
    subprocess.run([quantizer, str(bf16), str(quant_gguf), args.quant], check=True)

    if not args.keep_bf16:
        bf16.unlink(missing_ok=True)
        print(f"Removed bf16 intermediate {bf16.name} (pass --keep-bf16 to keep).")

    return quant_gguf


def main() -> int:
    args = parse_args()
    if not args.adapter.exists():
        raise SystemExit(f"adapter not found: {args.adapter} — run train.sh first.")

    merge_to_16bit(args)
    gguf_path = convert_to_gguf(args)

    if not gguf_path.exists():
        raise SystemExit(f"expected GGUF not produced: {gguf_path}")

    modelfile = args.out_dir / "Modelfile"
    modelfile.write_text(MODELFILE_TEMPLATE.format(gguf_filename=gguf_path.name))

    print(f"\nGGUF written -> {gguf_path}")
    print(f"Modelfile    -> {modelfile}")
    print("\nNext: ollama create cklang-gemma:dev -f " + str(modelfile))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
