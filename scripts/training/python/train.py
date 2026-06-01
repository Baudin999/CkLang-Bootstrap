#!/usr/bin/env python3
"""QLoRA fine-tune of Gemma 4 E4B-it on the CkLang corpus.

Reads:
  corpus.jsonl       — training examples (OAI chat format).
  corpus.eval.jsonl  — held-out eval set.

Produces:
  adapters/cklang-e4b/   — PEFT adapter (loadable on top of base for inference).
  runs/cklang-e4b/       — TRL trainer logs + per-epoch checkpoints.

Built on Unsloth's FastModel for memory-efficient QLoRA on a single 4090.
Default configuration sized for ~12GB VRAM with headroom.

Run via `./train.sh` (preferred) or:
    cd scripts/training && uv run --extra train python python/train.py
"""

from __future__ import annotations

# Disable torch.dynamo compilation BEFORE any torch import. Dynamo's
# ConfigModuleInstance gets captured in dataset.map closures and dill
# can't pickle it. This must be set before torch loads.
import os
os.environ["TORCHDYNAMO_DISABLE"] = "1"
os.environ["TORCH_COMPILE_DISABLE"] = "1"

# Disable HF's Xet download backend: its ~96-connection CAS storm hangs behind
# a VPN/NAT (the export step froze the base download at 4% this way). The
# classic single-stream CDN path is slower but does not stall. setdefault keeps
# an explicit HF_HUB_DISABLE_XET=0 override working.
os.environ.setdefault("HF_HUB_DISABLE_XET", "1")

import argparse
from pathlib import Path

# Unsloth MUST be imported before trl/transformers/peft so its monkey-patches
# (notably the Gemma 4 mask + forward patches) apply to the right symbols.
# Wrong order produced a 5D-vs-4D attention-mask expand() crash on step 0.
from unsloth import FastModel, is_bfloat16_supported

from datasets import disable_caching, load_dataset
from trl import SFTConfig, SFTTrainer

# Avoid dill pickling our labeling closures for fingerprint caching.
# The cached map() result is worthless for ~140 examples anyway.
disable_caching()

DEFAULT_MODEL = "unsloth/gemma-4-E4B-it"
DEFAULT_MAX_SEQ_LENGTH = 2048
DEFAULT_RANK = 16
SEED = 42

REPO_ROOT = Path(__file__).resolve().parents[3]
TRAINING_DIR = REPO_ROOT / "scripts" / "training"


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--model",
                   default=os.environ.get("CK_MODEL", DEFAULT_MODEL),
                   help=f"Base model (HF repo or local path). "
                        f"Overridable via CK_MODEL env var. Default: {DEFAULT_MODEL}")
    p.add_argument("--corpus", type=Path,
                   default=TRAINING_DIR / "corpus.jsonl")
    p.add_argument("--eval-corpus", type=Path,
                   default=TRAINING_DIR / "corpus.eval.jsonl")
    p.add_argument("--out", type=Path,
                   default=TRAINING_DIR / "adapters" / "cklang-e4b",
                   help="Adapter output directory.")
    p.add_argument("--epochs", type=int, default=3)
    p.add_argument("--batch-size", type=int, default=4)
    p.add_argument("--grad-accum", type=int, default=4)
    p.add_argument("--lr", type=float, default=2e-4)
    p.add_argument("--rank", type=int, default=DEFAULT_RANK)
    p.add_argument("--max-seq-length", type=int, default=DEFAULT_MAX_SEQ_LENGTH)
    return p.parse_args()


def main() -> int:
    args = parse_args()

    if not args.corpus.exists():
        raise SystemExit(f"corpus not found: {args.corpus} — run build-corpus.sh first.")
    if not args.eval_corpus.exists():
        raise SystemExit(f"eval corpus not found: {args.eval_corpus} — run build-corpus.sh first.")

    model, tokenizer = FastModel.from_pretrained(
        model_name=args.model,
        max_seq_length=args.max_seq_length,
        load_in_4bit=True,
        dtype=None,
    )

    model = FastModel.get_peft_model(
        model,
        r=args.rank,
        lora_alpha=args.rank * 2,
        lora_dropout=0,
        bias="none",
        target_modules="all-linear",
        use_gradient_checkpointing=True,
        random_state=SEED,
    )

    ds = load_dataset(
        "json",
        data_files={"train": str(args.corpus), "eval": str(args.eval_corpus)},
    )

    def to_text(example: dict) -> dict:
        return {
            "text": tokenizer.apply_chat_template(
                example["messages"],
                tokenize=False,
                add_generation_prompt=False,
            )
        }

    ds = ds.map(to_text, remove_columns=ds["train"].column_names)

    run_dir = TRAINING_DIR / "runs" / "cklang-e4b"

    sft_config = SFTConfig(
        output_dir=str(run_dir),
        dataset_text_field="text",
        max_length=args.max_seq_length,
        num_train_epochs=args.epochs,
        per_device_train_batch_size=args.batch_size,
        gradient_accumulation_steps=args.grad_accum,
        learning_rate=args.lr,
        lr_scheduler_type="cosine",
        warmup_steps=5,
        optim="adamw_8bit",
        weight_decay=0.01,
        bf16=is_bfloat16_supported(),
        fp16=not is_bfloat16_supported(),
        logging_steps=1,
        save_strategy="epoch",
        eval_strategy="epoch",
        report_to="none",
        seed=SEED,
        packing=False,
        dataset_num_proc=1,
        dataloader_num_workers=0,
    )

    trainer = SFTTrainer(
        model=model,
        processing_class=tokenizer,
        train_dataset=ds["train"],
        eval_dataset=ds["eval"],
        args=sft_config,
    )

    # TODO: re-enable train_on_responses_only once Unsloth + TRL + dill
    # compat is fixed (closure captures torch._dynamo ConfigModuleInstance
    # which dill can't pickle). For 140-example corpus the assistant
    # tokens dominate the loss anyway, so skipping the mask is benign.

    print("=" * 60)
    print(f"Base model        : {args.model}")
    print(f"Train examples    : {len(ds['train'])}")
    print(f"Eval examples     : {len(ds['eval'])}")
    print(f"LoRA rank / alpha : {args.rank} / {args.rank * 2}")
    print(f"Epochs            : {args.epochs}")
    print(f"Effective batch   : {args.batch_size * args.grad_accum}")
    print(f"Run dir           : {run_dir}")
    print("=" * 60)

    trainer.train()

    args.out.mkdir(parents=True, exist_ok=True)
    model.save_pretrained(str(args.out))
    tokenizer.save_pretrained(str(args.out))
    print(f"\nAdapter saved -> {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
