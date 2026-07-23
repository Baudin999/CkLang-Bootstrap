#!/usr/bin/env python3
"""Run the trained adapter against the held-out eval corpus.

For each record in corpus.eval.jsonl:
  - Take all messages except the trailing assistant turn as the prompt.
  - Generate greedy continuation (deterministic — no sampling).
  - Compare against the held-out assistant content.

Metrics are coarse on purpose. With a 12-example eval set the numbers are
noise; the qualitative stdout dump is the real signal for first slices.

Outputs:
  eval_results/predictions.jsonl   — full prompt/expected/generated triples.

Run via `./eval.sh` (preferred) or:
    cd scripts/training && uv run --extra train python python/eval.py
"""

from __future__ import annotations

# Disable HF's Xet download backend BEFORE any HF/unsloth import: its
# ~96-connection CAS storm hangs behind a VPN/NAT (the export step froze the
# base download at 4% this way). The classic single-stream CDN path is slower
# but does not stall. setdefault keeps an explicit HF_HUB_DISABLE_XET=0 override.
import os
os.environ.setdefault("HF_HUB_DISABLE_XET", "1")

import argparse
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

import torch
from unsloth import FastModel

REPO_ROOT = Path(__file__).resolve().parents[3]
TRAINING_DIR = REPO_ROOT / "scripts" / "training"


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--adapter", type=Path,
                   default=TRAINING_DIR / "adapters" / "cklang-e4b",
                   help="Adapter directory saved by train.py.")
    p.add_argument("--eval-corpus", type=Path,
                   default=TRAINING_DIR / "corpus.eval.jsonl")
    p.add_argument("--out", type=Path,
                   default=TRAINING_DIR / "eval_results" / "predictions.jsonl")
    p.add_argument("--max-new-tokens", type=int, default=512)
    p.add_argument("--print-samples", type=int, default=5,
                   help="Pretty-print the first N predictions to stderr.")
    p.add_argument("--limit", type=int, default=None,
                   help="Optional cap on eval examples (for quick checks).")
    p.add_argument("--compiler", type=Path,
                   default=None,
                   help="ckc binary. Defaults to the workspace debug binary, then PATH.")
    p.add_argument("--stdlib", type=Path, default=None,
                   help="CkLang stdlib root passed to ckc check.")
    p.add_argument("--no-compile", action="store_true",
                   help="Skip compiler validation (only useful for model smoke tests).")
    return p.parse_args()


def split_last_assistant(messages: list[dict]) -> tuple[list[dict], str]:
    """Return (prompt_messages, expected_assistant_text)."""
    if not messages or messages[-1]["role"] != "assistant":
        raise ValueError("expected last message to be the assistant response")
    return messages[:-1], messages[-1]["content"]


def load_jsonl(path: Path) -> list[dict]:
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def compiler_path(requested: Path | None) -> str:
    if requested is not None:
        if not requested.is_file():
            raise SystemExit(f"compiler not found: {requested}")
        return str(requested)
    workspace = REPO_ROOT / "src" / "rust" / "target" / "debug" / "ckc"
    if workspace.is_file():
        return str(workspace)
    found = shutil.which("ckc")
    if found:
        return found
    raise SystemExit(
        "ckc not found; build it with `cargo build -p ckc` or pass --compiler"
    )


def generated_source(text: str) -> str:
    """Extract a fenced response without hiding the original generation."""
    stripped = text.strip()
    if "```" not in stripped:
        return stripped
    lines = stripped.splitlines()
    start = next((i for i, line in enumerate(lines) if line.strip().startswith("```")), None)
    if start is None:
        return stripped
    end = next((i for i in range(start + 1, len(lines))
                if lines[i].strip() == "```"), None)
    return "\n".join(lines[start + 1:end] if end is not None else lines[start + 1:]).strip()


def check_source(source: str, compiler: str, stdlib: Path | None) -> dict:
    """Compile one generated file and return machine-readable oracle output."""
    with tempfile.TemporaryDirectory(prefix="cklang-eval-") as tmp:
        path = Path(tmp) / "Main.ck"
        path.write_text(source + "\n", encoding="utf-8")
        command = [compiler, "check", str(path)]
        if stdlib is not None:
            command += ["--stdlib", str(stdlib)]
        result = subprocess.run(
            command,
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
    diagnostics = (result.stdout + result.stderr).strip()
    return {
        "compiled": result.returncode == 0,
        "compiler_exit_code": result.returncode,
        "compiler_output": diagnostics,
    }


def print_sample(idx: int, record: dict) -> None:
    import sys
    print(f"\n=== sample {idx + 1} ({record['kind']}, {record['source_fixture']}) ===",
          file=sys.stderr)
    print("--- expected ---", file=sys.stderr)
    print(record["expected"], file=sys.stderr)
    print("--- generated ---", file=sys.stderr)
    print(record["generated"], file=sys.stderr)


def main() -> int:
    args = parse_args()
    if not args.adapter.exists():
        raise SystemExit(f"adapter not found: {args.adapter} — run train.sh first.")
    if not args.eval_corpus.exists():
        raise SystemExit(f"eval corpus not found: {args.eval_corpus} — run build-corpus.sh first.")

    ckc = None if args.no_compile else compiler_path(args.compiler)
    if ckc:
        print(f"Compiler oracle    : {ckc}")

    model, tokenizer = FastModel.from_pretrained(
        model_name=str(args.adapter),
        max_seq_length=2048,
        load_in_4bit=True,
        dtype=None,
    )
    FastModel.for_inference(model)

    examples = load_jsonl(args.eval_corpus)
    if args.limit:
        examples = examples[: args.limit]

    args.out.parent.mkdir(parents=True, exist_ok=True)
    results: list[dict] = []
    diag_exact = 0
    diag_total = 0
    codegen_nonempty = 0
    codegen_total = 0
    codegen_compiled = 0
    codegen_compile_total = 0

    for idx, ex in enumerate(examples):
        prompt_messages, expected = split_last_assistant(ex["messages"])
        prompt_text = tokenizer.apply_chat_template(
            prompt_messages, tokenize=False, add_generation_prompt=True
        )
        inputs = tokenizer(text=prompt_text, return_tensors="pt").to(model.device)
        with torch.no_grad():
            out_ids = model.generate(
                **inputs,
                max_new_tokens=args.max_new_tokens,
                do_sample=False,
                use_cache=True,
            )
        generated_ids = out_ids[0][inputs.input_ids.shape[1]:]
        generated = tokenizer.decode(generated_ids, skip_special_tokens=True).strip()

        record = {
            "source_fixture": ex["source_fixture"],
            "kind": ex["kind"],
            "expected": expected,
            "generated": generated,
        }
        if ckc and ex["kind"] in ("code-gen", "impl-from-header"):
            source = generated_source(generated)
            record["normalized_source"] = source
            oracle = check_source(source, ckc, args.stdlib)
            record.update(oracle)
            codegen_compile_total += 1
            if oracle["compiled"]:
                codegen_compiled += 1
        results.append(record)

        if ex["kind"] == "diagnostics":
            diag_total += 1
            if generated.strip() == expected.strip():
                diag_exact += 1
        elif ex["kind"] in ("code-gen", "impl-from-header"):
            codegen_total += 1
            if generated.strip():
                codegen_nonempty += 1

        if idx < args.print_samples:
            print_sample(idx, record)

    with open(args.out, "w", encoding="utf-8") as f:
        for r in results:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")

    print("\n" + "=" * 60)
    print(f"Evaluated          : {len(examples)} examples")
    if diag_total:
        print(f"Diagnostics exact  : {diag_exact}/{diag_total} "
              f"({100 * diag_exact / diag_total:.1f}%)")
    if codegen_total:
        print(f"Code-gen non-empty : {codegen_nonempty}/{codegen_total} "
              f"({100 * codegen_nonempty / codegen_total:.1f}%)")
    if codegen_compile_total:
        print(f"Code-gen compiles  : {codegen_compiled}/{codegen_compile_total} "
              f"({100 * codegen_compiled / codegen_compile_total:.1f}%)")
    print(f"Predictions saved  -> {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
