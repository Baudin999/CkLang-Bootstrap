#!/usr/bin/env python3
"""Build the continued-pretraining (CPT) corpus from CkLang's own text.

SFT (build_corpus.py) teaches the model to *behave* as a CkLang assistant from
a few hundred instruction pairs. It does not teach the *language* — for that the
model needs raw next-token exposure to a large body of CkLang text, which is
what continued pre-training is for. This builder gathers that text:

  - docs/**/*.md             — the design docs: prose that explains CkLang's
                               semantics (effects, actors, the error model, the
                               type system) in English the base model already
                               understands, plus the CkLang code examples
                               embedded throughout them.
  - tests/corpus/**/*.ck/.ckh — the real example apps: clean, trap-gated,
                               current CkLang source.

Output: pretrain.jsonl — one chunk per line, `{"text": ..., "source": ...}`.
Markdown is packed into ~MAX_CHARS chunks on paragraph boundaries so nothing is
silently truncated; corpus source files are emitted whole (one file per chunk),
since a module is a meaningful unit.

CAVEAT (known, accepted for now): the docs are a *design conversation*, not
clean ground truth — they still contain superseded decisions, `PROPOSED`
sections, and rejected alternatives. Training raw on that teaches some
out-of-date forms as valid CkLang. The docs cleanup that removes them is a
separate, later pass; until then this corpus is deliberately un-curated. When
that pass lands, narrow the include set here (or add a section-level skip) so
CPT only sees current-language text.

Pure stdlib. No deps. Run via `uv run python python/build_pretrain.py` from
`scripts/training/`, or via `./build-pretrain.sh`.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
DOCS_DIR = REPO_ROOT / "docs"
CORPUS_DIR = REPO_ROOT / "tests" / "corpus"
OUT_DIR = REPO_ROOT / "scripts" / "training"

# ~MAX_CHARS keeps a chunk comfortably under a 2048-token sequence (~4 chars/
# token), so the CPT trainer rarely truncates a chunk mid-thought.
MAX_CHARS = 6000


def pack_markdown(text: str, max_chars: int) -> list[str]:
    """Greedily pack a doc into <=max_chars chunks on blank-line boundaries.

    A single paragraph longer than max_chars is emitted on its own (the trainer
    truncates it, but the break is reported, never silent — see main()).
    """
    paras = [p for p in text.split("\n\n") if p.strip()]
    chunks: list[str] = []
    cur: list[str] = []
    cur_len = 0
    for para in paras:
        plen = len(para) + 2
        if cur and cur_len + plen > max_chars:
            chunks.append("\n\n".join(cur))
            cur, cur_len = [], 0
        cur.append(para)
        cur_len += plen
    if cur:
        chunks.append("\n\n".join(cur))
    return chunks


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--docs", type=Path, default=DOCS_DIR,
                   help="Root of the markdown design docs.")
    p.add_argument("--corpus", type=Path, default=CORPUS_DIR,
                   help="Root of the real example-app corpus (raw .ck/.ckh).")
    p.add_argument("--out", type=Path, default=OUT_DIR / "pretrain.jsonl")
    p.add_argument("--max-chars", type=int, default=MAX_CHARS)
    p.add_argument("--print-samples", type=int, default=0)
    args = p.parse_args()

    records: list[dict] = []
    oversize = 0

    # 1. Docs — packed into chunks.
    for path in sorted(args.docs.rglob("*.md")):
        text = path.read_text(encoding="utf-8").strip()
        if not text:
            continue
        src = path.relative_to(REPO_ROOT).as_posix()
        for chunk in pack_markdown(text, args.max_chars):
            if len(chunk) > args.max_chars:
                oversize += 1
            records.append({"text": chunk, "source": src})

    # 2. Corpus source — one module file per chunk (whole module is the unit).
    for path in sorted(args.corpus.rglob("*")):
        if not (path.is_file() and path.suffix in {".ck", ".ckh"}):
            continue
        text = path.read_text(encoding="utf-8").strip()
        if not text:
            continue
        src = path.relative_to(REPO_ROOT).as_posix()
        if len(text) > args.max_chars:
            oversize += 1
        records.append({"text": text, "source": src})

    args.out.parent.mkdir(parents=True, exist_ok=True)
    with open(args.out, "w", encoding="utf-8") as f:
        for r in records:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")

    total_chars = sum(len(r["text"]) for r in records)
    for i in range(min(args.print_samples, len(records))):
        print(f"--- sample {i + 1} (from {records[i]['source']}) ---",
              file=sys.stderr)
        print(records[i]["text"][:800], file=sys.stderr)
        print("", file=sys.stderr)

    print(f"Chunks            : {len(records)}  ->  {args.out}")
    print(f"Total chars       : {total_chars}  (~{total_chars // 4} tokens, "
          "4 chars/token rough)")
    print(f"Oversize chunks   : {oversize}  (single units > --max-chars; "
          "trainer truncates these)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
