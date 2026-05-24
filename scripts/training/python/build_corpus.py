#!/usr/bin/env python3
"""Walk tests/**/*.cktest and emit training pairs for QLoRA fine-tuning.

Produces two JSONL files:
  - corpus.jsonl       — ~90% training set
  - corpus.eval.jsonl  — ~10% held-out evaluation set

Split is deterministic per fixture path (sha1 mod 100), so re-runs are
byte-identical and the eval set never leaks between runs.

Each line is an OpenAI-style chat record:
  {"messages": [system, user, assistant], "source_fixture": "...", "kind": "..."}

Two example kinds, both grounded in the .cktest fixture format documented
in `tests/README.md`:

  - "code-gen"     — prompt asks for a CkLang program matching the
                     fixture's topic (dir/stem); response is the
                     fixture's first `# page:` body.
  - "diagnostics"  — prompt shows the code; response is the fixture's
                     `# expected: diagnostics` body. Skipped when
                     diagnostics == "(none)".

Pure stdlib. No deps. Run via `uv run python python/build_corpus.py`
from `scripts/training/`, or via `./build-corpus.sh`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from dataclasses import dataclass
from pathlib import Path

SYSTEM_PROMPT = (
    "You are an expert in CkLang, a statically-typed programming language "
    "designed for AI authorship. CkLang has explicit effects, actor-based "
    "concurrency, and a four-failure-mode error model "
    "(happy / error / invalid-state / panic). Be precise. Prefer the "
    "canonical form. Module headers start with `mod <Name>`."
)

REPO_ROOT = Path(__file__).resolve().parents[3]
TESTS_DIR = REPO_ROOT / "tests"
OUT_DIR = REPO_ROOT / "scripts" / "training"

EVAL_FRACTION = 0.10


@dataclass(frozen=True)
class Section:
    directive: str  # e.g. "page: /src/main.ck", "expected: tokens"
    body: str


@dataclass(frozen=True)
class Fixture:
    path: Path
    sections: tuple[Section, ...]


def parse_fixture(text: str) -> tuple[Section, ...]:
    sections: list[Section] = []
    cur_directive: str | None = None
    cur_body: list[str] = []
    for line in text.splitlines():
        stripped = line.rstrip()
        is_header = (
            stripped.startswith("# page:")
            or stripped.startswith("# expected:")
            or stripped == "# tests"
        )
        if is_header:
            if cur_directive is not None:
                sections.append(Section(cur_directive, "\n".join(cur_body).strip()))
            cur_directive = stripped[2:]  # drop "# "
            cur_body = []
        elif cur_directive is not None:
            cur_body.append(line)
    if cur_directive is not None:
        sections.append(Section(cur_directive, "\n".join(cur_body).strip()))
    return tuple(sections)


def first_page(fixture: Fixture) -> tuple[str, str] | None:
    """Return (page_path, source) for the first `# page:` section, or None."""
    for s in fixture.sections:
        if s.directive.startswith("page: "):
            return s.directive[len("page: "):].strip(), s.body
    return None


def expected(fixture: Fixture, kind: str) -> str | None:
    """Return the body of `# expected: <kind>` if present, else None."""
    needle = f"expected: {kind}"
    for s in fixture.sections:
        if s.directive == needle:
            return s.body
    return None


def topic_for(fixture_path: Path) -> str:
    """Topic derived from path relative to tests/, e.g. `lex/program_basic`."""
    rel = fixture_path.relative_to(TESTS_DIR)
    return rel.with_suffix("").as_posix()


def goes_to_eval(fixture_path: Path) -> bool:
    rel = fixture_path.relative_to(TESTS_DIR).as_posix().encode("utf-8")
    h = int.from_bytes(hashlib.sha1(rel).digest()[:8], "big")
    return (h % 100) < int(EVAL_FRACTION * 100)


def make_example(messages: list[dict], fixture_path: Path, kind: str) -> dict:
    return {
        "messages": [{"role": "system", "content": SYSTEM_PROMPT}, *messages],
        "source_fixture": fixture_path.relative_to(REPO_ROOT).as_posix(),
        "kind": kind,
    }


def examples_for(fixture: Fixture) -> list[dict]:
    out: list[dict] = []
    page = first_page(fixture)
    if page is None:
        return out
    page_path, source = page
    if not source.strip():
        return out

    topic = topic_for(fixture.path)

    out.append(make_example(
        [
            {
                "role": "user",
                "content": (
                    f"Write a CkLang program for the topic `{topic}`. "
                    f"Save it at `{page_path}`. Output only the code, "
                    "no commentary."
                ),
            },
            {"role": "assistant", "content": source},
        ],
        fixture.path,
        kind="code-gen",
    ))

    diags = expected(fixture, "diagnostics")
    if diags is not None and diags != "(none)":
        out.append(make_example(
            [
                {
                    "role": "user",
                    "content": (
                        f"The CkLang file at `{page_path}` contains:\n\n"
                        f"```cklang\n{source}\n```\n\n"
                        "List the diagnostics the CkLang compiler emits, "
                        "in the canonical compiler format."
                    ),
                },
                {"role": "assistant", "content": diags},
            ],
            fixture.path,
            kind="diagnostics",
        ))

    return out


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--tests", type=Path, default=TESTS_DIR,
                   help="Root of .cktest fixtures.")
    p.add_argument("--out-train", type=Path, default=OUT_DIR / "corpus.jsonl")
    p.add_argument("--out-eval", type=Path, default=OUT_DIR / "corpus.eval.jsonl")
    p.add_argument("--print-samples", type=int, default=0,
                   help="Pretty-print the first N produced examples for inspection.")
    args = p.parse_args()

    fixtures: list[Fixture] = []
    for path in sorted(args.tests.rglob("*.cktest")):
        text = path.read_text(encoding="utf-8")
        fixtures.append(Fixture(path, parse_fixture(text)))

    train_count = 0
    eval_count = 0
    by_kind: dict[str, int] = {}
    samples_printed = 0

    args.out_train.parent.mkdir(parents=True, exist_ok=True)
    args.out_eval.parent.mkdir(parents=True, exist_ok=True)

    with open(args.out_train, "w", encoding="utf-8") as ftrain, \
         open(args.out_eval, "w", encoding="utf-8") as feval:
        for fx in fixtures:
            target = feval if goes_to_eval(fx.path) else ftrain
            for ex in examples_for(fx):
                target.write(json.dumps(ex, ensure_ascii=False) + "\n")
                by_kind[ex["kind"]] = by_kind.get(ex["kind"], 0) + 1
                if target is feval:
                    eval_count += 1
                else:
                    train_count += 1

                if samples_printed < args.print_samples:
                    samples_printed += 1
                    print(f"--- sample {samples_printed} "
                          f"({ex['kind']}, from {ex['source_fixture']}) ---",
                          file=sys.stderr)
                    for m in ex["messages"]:
                        print(f"[{m['role']}]", file=sys.stderr)
                        print(m["content"], file=sys.stderr)
                        print("", file=sys.stderr)

    print(f"Fixtures scanned : {len(fixtures)}")
    print(f"Train examples   : {train_count}  ->  {args.out_train}")
    print(f"Eval examples    : {eval_count}  ->  {args.out_eval}")
    print(f"By kind          : {by_kind}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
