#!/usr/bin/env python3
"""Build **infill** and **repair** training pairs by deleting lines from valid apps.

Whole-file code-gen (`build_corpus.py`) yields one example per corpus file —
337 of them. That is a thin dataset, and it trains the wrong shape of skill:
nobody asks a model to emit a whole app from a one-line prompt. What you
actually do all day is *finish a file that already exists* and *fix one the
compiler is complaining about*.

Deleting lines from a known-good app produces both, mechanically, with ground
truth attached:

  - **infill**  — the file with a hole marked `<<<FILL>>>`; the answer is the
                  lines that were removed. Label is exact, so no compiler is
                  needed to train on it.
  - **repair**  — the same holed file plus the **real diagnostics `ckc` emits
                  for it**; the answer is the original file. This is the
                  debugging skill, and the error text is not synthesized — it
                  is what the compiler actually said.

One mutation, one compiler call, two examples. The compiler call is what makes
the pair honest: it is how we know the hole really breaks the build, and it is
where the diagnostics come from.

# The reward tiers (what "correct" means)

    exact match to the deleted lines   free      — the label IS the truth
    compiles clean                     ~20 ms    — `ckc check <project>`
    runs / test passes                 ~50 ms    — needs the container today

For supervised training on this file's output only the first tier is needed:
the deleted lines are the label. The compiler tiers matter when the *model's
own* samples are being filtered (rejection sampling / RLVF), which is a
different loop — see `docs/ai-training.md`.

# Determinism

Hole sites are drawn from a `random.Random` seeded by the file's repo-relative
path, so re-runs are byte-identical. The train/eval split reuses
`build_corpus.goes_to_eval`, keyed on the **app** — an app's files never
straddle the split, so a hole in `Main.ck` cannot leak the answer to a hole in
its sibling.

Pure stdlib. Run via `./build-infill.sh`, or:
    cd scripts/training && python3 python/build_infill.py
"""

from __future__ import annotations

import argparse
import concurrent.futures
import hashlib
import json
import random
import sys
from dataclasses import dataclass
from pathlib import Path

from build_corpus import (
    SYSTEM_PROMPT,
    corpus_apps,
    file_role,
    goes_to_eval,
)
from oracle import CORPUS_STDLIB, REPO_ROOT, app_checks_clean, check_in_app, compiler_path

OUT_DIR = REPO_ROOT / "scripts" / "training"
CORPUS_DIR = REPO_ROOT / "tests" / "corpus"

FILL_MARKER = "<<<FILL>>>"

#: Concurrent `ckc` subprocesses. Deliberately modest: this box has one owner
#: sitting in front of it and may be running sibling agents (CLAUDE.md, "the
#: machine is finite"). 8 leaves most of the machine alone; the whole sweep is
#: seconds either way.
DEFAULT_WORKERS = 8


# --------------------------------------------------------------------------- #
# Hole selection                                                               #
# --------------------------------------------------------------------------- #

def is_code_line(line: str) -> bool:
    """True for a line worth deleting: not blank, not a `//` comment.

    Corpus files open with long `//` design headers. Blanking one teaches
    prose, not CkLang, and it never breaks the build — so it is never a hole.
    """
    stripped = line.strip()
    return bool(stripped) and not stripped.startswith("//")


def hole_sites(
    lines: list[str], rng: random.Random, count: int, max_span: int
) -> list[tuple[int, int]]:
    """Pick up to `count` disjoint (start, span) holes over code lines."""
    eligible = [i for i, line in enumerate(lines) if is_code_line(line)]
    if not eligible:
        return []
    chosen: list[tuple[int, int]] = []
    taken: set[int] = set()
    for start in rng.sample(eligible, min(len(eligible), count * 3)):
        if len(chosen) >= count:
            break
        span = rng.randint(1, max_span)
        span = min(span, len(lines) - start)
        block = set(range(start, start + span))
        # Keep holes disjoint, and never swallow the whole file.
        if block & taken or len(taken) + span > max(1, len(eligible) - 1):
            continue
        if not any(is_code_line(lines[i]) for i in block):
            continue
        taken |= block
        chosen.append((start, span))
    return sorted(chosen)


# --------------------------------------------------------------------------- #
# Example construction                                                         #
# --------------------------------------------------------------------------- #

@dataclass(frozen=True)
class Mutation:
    """One deletion: which file, which lines, and the texts it produces.

    The full-file `holed` text is what goes to the **compiler**; the windowed
    renderings below are what go to the **model**. Those are deliberately not
    the same string — see [`window`].
    """
    path: Path            # the real file on disk
    app_key: str
    siblings: tuple[str, ...]
    lines: tuple[str, ...]  # the original file, split
    start: int              # first deleted line index
    span: int               # how many lines were deleted
    holed: str              # WHOLE file with the span replaced by FILL_MARKER

    @property
    def removed(self) -> str:
        """The deleted lines, verbatim — the infill label."""
        return "\n".join(self.lines[self.start:self.start + self.span])


def make_mutation(
    path: Path, app_key: str, siblings: tuple[str, ...],
    lines: list[str], start: int, span: int,
) -> Mutation:
    indent = " " * (len(lines[start]) - len(lines[start].lstrip()))
    holed_lines = lines[:start] + [f"{indent}{FILL_MARKER}"] + lines[start + span:]
    return Mutation(
        path=path, app_key=app_key, siblings=siblings,
        lines=tuple(lines), start=start, span=span,
        holed="\n".join(holed_lines),
    )


def window(m: Mutation, ctx: int) -> tuple[int, int]:
    """The `[lo, hi)` line range shown to the model around the hole.

    Whole files are what the compiler needs and what the model does NOT. Corpus
    files run to hundreds of lines, and embedding one puts the example far past
    any sane `max_seq_length` — measured against the Gemma tokenizer, the
    whole-file form left 57% of infill and 94% of repair examples over a
    1024-token budget, truncated from the right, which is exactly where the
    answer lives. A window is also the honest task: completion sees the code
    around the cursor, not the file entire.
    """
    lo = max(0, m.start - ctx)
    hi = min(len(m.lines), m.start + m.span + ctx)
    return lo, hi


def render(body: list[str], lo: int, hi: int, total: int) -> str:
    """Fence `body`, marking elision so the model knows the file continues."""
    head = "// … earlier lines omitted …\n" if lo > 0 else ""
    tail = "\n// … later lines omitted …" if hi < total else ""
    return f"{head}{chr(10).join(body)}{tail}"


def sibling_clause(siblings: tuple[str, ...]) -> str:
    if not siblings:
        return ""
    return " The app's other files are: " + ", ".join(f"`{n}`" for n in siblings) + "."


def make_example(messages: list[dict], source: Path, kind: str, extra: dict) -> dict:
    return {
        "messages": [{"role": "system", "content": SYSTEM_PROMPT}, *messages],
        "source_fixture": source.relative_to(REPO_ROOT).as_posix(),
        "kind": kind,
        **extra,
    }


def infill_example(m: Mutation, breaks_build: bool, ctx: int) -> dict:
    """'Here is the code around a hole — what goes in it?'"""
    app = m.app_key.split("/")[0]
    lo, hi = window(m, ctx)
    indent = " " * (len(m.lines[m.start]) - len(m.lines[m.start].lstrip()))
    body = (
        list(m.lines[lo:m.start])
        + [f"{indent}{FILL_MARKER}"]
        + list(m.lines[m.start + m.span:hi])
    )
    return make_example(
        [
            {
                "role": "user",
                "content": (
                    f"Here is a section of `{m.path.name}`, {file_role(m.path)}, "
                    f"from the CkLang `{app}` app, with one part removed and "
                    f"replaced by `{FILL_MARKER}`.{sibling_clause(m.siblings)}\n\n"
                    f"```cklang\n{render(body, lo, hi, len(m.lines))}\n```\n\n"
                    f"Write only the CkLang line(s) that belong at `{FILL_MARKER}`. "
                    "No commentary, no fences, no surrounding code."
                ),
            },
            {"role": "assistant", "content": m.removed},
        ],
        m.path,
        kind="infill",
        # `holed_source` is the WHOLE file — the eval splices the generation
        # into it and hands the result to the compiler. The prompt is windowed;
        # the thing being compiled cannot be.
        extra={"breaks_build": breaks_build, "holed_source": m.holed},
    )


def repair_example(m: Mutation, diagnostics: str, ctx: int) -> dict:
    """'Here is broken code and what the compiler said — fix it.'

    No `<<<FILL>>>` marker: the model must *locate* the fault from the
    diagnostics, which is the actual debugging skill. The answer is the
    corrected version of the shown section, not the whole file — bounded, and
    closer to how a fix is really applied.
    """
    app = m.app_key.split("/")[0]
    # A TIGHTER window than infill, deliberately. Repair carries three payloads
    # — the broken section, the diagnostics, and a corrected section as the
    # answer — so it costs roughly twice an infill at the same width. It also
    # needs less: the diagnostics already say where the fault is, which is the
    # context infill has to infer from surrounding code.
    lo, hi = window(m, max(6, ctx // 2))
    broken = list(m.lines[lo:m.start]) + list(m.lines[m.start + m.span:hi])
    return make_example(
        [
            {
                "role": "user",
                "content": (
                    f"This section of `{m.path.name}` from the CkLang `{app}` app "
                    f"does not compile.{sibling_clause(m.siblings)}\n\n"
                    f"```cklang\n{render(broken, lo, hi, len(m.lines))}\n```\n\n"
                    "The CkLang compiler reports:\n\n"
                    f"```\n{diagnostics}\n```\n\n"
                    "Fix it. Output only the corrected version of the section "
                    "shown above, with no commentary."
                ),
            },
            {
                "role": "assistant",
                "content": render(list(m.lines[lo:hi]), lo, hi, len(m.lines)),
            },
        ],
        m.path,
        kind="repair",
        extra={},
    )


# --------------------------------------------------------------------------- #
# Driver                                                                       #
# --------------------------------------------------------------------------- #

#: Longest diagnostics block put in a `repair` prompt. One deletion can cascade
#: into hundreds of lines of errors; past the first few the rest is repetition,
#: and it would dominate the example's token budget.
MAX_DIAGNOSTIC_LINES = 12


def clip_diagnostics(text: str) -> str:
    """Keep the first `MAX_DIAGNOSTIC_LINES` lines, saying so if any were cut."""
    lines = text.splitlines()
    if len(lines) <= MAX_DIAGNOSTIC_LINES:
        return text
    dropped = len(lines) - MAX_DIAGNOSTIC_LINES
    return "\n".join(lines[:MAX_DIAGNOSTIC_LINES] + [f"... {dropped} more line(s)"])


#: Characters per token for CkLang under a BPE code tokenizer, measured against
#: the Gemma tokenizer over this corpus: median 3.18, and a p1 of 2.36 for the
#: densest examples (CkLang is punctuation-heavy — `::`, `<>`, `.` all split).
#: Only an estimate — the builder stays stdlib-pure and will not import a
#: tokenizer — so the MEDIAN drives the printed report while the char cap below
#: is set from the WORST case, where a guarantee is what is wanted.
CHARS_PER_TOKEN = 3.2


def example_chars(example: dict) -> int:
    """Total prompt+answer characters — the proxy the char budget is applied to."""
    return sum(len(m["content"]) for m in example["messages"])


def report_lengths(*paths: Path) -> None:
    """Print the example-length distribution, so `max_seq_length` is a measurement.

    A too-small `max_seq_length` does not error — it silently truncates from the
    right, which is where the assistant's answer is. That failure is invisible
    in the loss curve and fatal to the data, so the builder reports the shape of
    what it produced rather than leaving it to be discovered later.
    """
    lengths: dict[str, list[int]] = {}
    for path in paths:
        if not path.exists():
            continue
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            row = json.loads(line)
            chars = sum(len(m["content"]) for m in row["messages"])
            lengths.setdefault(row["kind"], []).append(chars)
    if not lengths:
        return
    print()
    print(f"Example length (estimated tokens @ {CHARS_PER_TOKEN} chars/token):")
    print(f"  {'kind':<10}{'n':>6}{'median':>9}{'p90':>8}{'p99':>8}{'max':>8}")
    everything: list[int] = []
    for kind, values in sorted(lengths.items()):
        values.sort()
        everything += values
        def q(fraction: float, v: list[int] = values) -> int:
            return int(v[min(len(v) - 1, int(len(v) * fraction))] / CHARS_PER_TOKEN)
        print(f"  {kind:<10}{len(values):>6}{q(0.5):>9}{q(0.9):>8}{q(0.99):>8}"
              f"{int(values[-1] / CHARS_PER_TOKEN):>8}")
    everything.sort()
    p99 = int(everything[int(len(everything) * 0.99)] / CHARS_PER_TOKEN)
    print(f"  → suggested --max-seq-length: {max(512, 1 << (p99 - 1).bit_length())} "
          f"(p99 is ~{p99} tokens)")


def score(m: Mutation, ckc: str, stdlib: Path) -> tuple[Mutation, bool, str]:
    """Ask the compiler what the hole did. Returns (mutation, breaks_build, diags)."""
    holed_source = m.holed.replace(FILL_MARKER, "")
    verdict = check_in_app(holed_source, m.path, ckc, stdlib)
    return m, not verdict["compiled"], clip_diagnostics(verdict["compiler_output"])


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--corpus", type=Path, default=CORPUS_DIR)
    p.add_argument("--out-train", type=Path, default=OUT_DIR / "infill.jsonl")
    p.add_argument("--out-eval", type=Path, default=OUT_DIR / "infill.eval.jsonl")
    p.add_argument("--holes-per-file", type=int, default=6)
    p.add_argument("--max-hole-lines", type=int, default=3)
    p.add_argument("--max-example-chars", type=int, default=4800,
                   help="Drop any example longer than this. Bounds line WIDTH, "
                        "which the line-count window cannot. Set from the "
                        "p1 density (2.36 chars/token) against a 2048-token "
                        "budget — a near-guarantee that keeps the data a "
                        "worst-case cap would throw away.")
    p.add_argument("--context-lines", type=int, default=16,
                   help="Lines of surrounding code shown either side of the hole. "
                        "The prompt is a WINDOW, not the whole file — see `window`. "
                        "Default 16 keeps p99 inside a 1024-token budget.")
    p.add_argument("--workers", type=int, default=DEFAULT_WORKERS,
                   help=f"Concurrent ckc processes (default {DEFAULT_WORKERS}).")
    p.add_argument("--compiler", type=Path, default=None)
    p.add_argument("--stdlib", type=Path, default=CORPUS_STDLIB)
    p.add_argument("--limit-apps", type=int, default=None,
                   help="Only the first N apps — for a quick smoke run.")
    args = p.parse_args()

    ckc = compiler_path(args.compiler)
    print(f"Compiler         : {ckc}")

    apps = corpus_apps(args.corpus)
    if args.limit_apps:
        apps = apps[: args.limit_apps]

    mutations: list[Mutation] = []
    skipped_apps = 0
    for app_key, files in apps:
        app_dir = (args.corpus / app_key).resolve()
        # Only mutate apps that compile today: a hole in an app that is already
        # broken produces diagnostics that describe the app's own gap, not the
        # hole, and a "repair" answer that still does not compile.
        if not app_checks_clean(ckc, app_dir, args.stdlib):
            skipped_apps += 1
            continue
        names = tuple(f.name for f in files)
        for path in files:
            text = path.read_text(encoding="utf-8")
            if not text.strip():
                continue
            lines = text.rstrip("\n").split("\n")
            rel = path.relative_to(REPO_ROOT).as_posix()
            rng = random.Random(
                int.from_bytes(hashlib.sha1(rel.encode()).digest()[:8], "big")
            )
            siblings = tuple(n for n in names if n != path.name)
            for start, span in hole_sites(
                lines, rng, args.holes_per_file, args.max_hole_lines
            ):
                mutations.append(
                    make_mutation(path, app_key, siblings, lines, start, span)
                )

    print(f"Apps             : {len(apps)}  ({skipped_apps} skipped — do not check clean)")
    print(f"Mutations        : {len(mutations)}")
    print(f"Compiling each   : {args.workers} concurrent `ckc check` …")

    results: list[tuple[Mutation, bool, str]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
        futures = [pool.submit(score, m, ckc, args.stdlib) for m in mutations]
        for done, fut in enumerate(concurrent.futures.as_completed(futures), 1):
            results.append(fut.result())
            if done % 250 == 0:
                print(f"  {done}/{len(futures)}", file=sys.stderr)

    # Stable order: the pool completes out of order, and the output must not.
    results.sort(key=lambda r: (r[0].path.as_posix(), r[0].removed))

    train_count = eval_count = 0
    oversized = 0
    by_kind: dict[str, int] = {}
    breaking = 0

    args.out_train.parent.mkdir(parents=True, exist_ok=True)
    with open(args.out_train, "w", encoding="utf-8") as ftrain, \
         open(args.out_eval, "w", encoding="utf-8") as feval:
        for m, breaks_build, diagnostics in results:
            examples = [infill_example(m, breaks_build, args.context_lines)]
            # A repair pair is only honest when the hole actually broke the
            # build AND the compiler said something about it.
            if breaks_build and diagnostics.strip():
                examples.append(repair_example(m, diagnostics, args.context_lines))
                breaking += 1
            # Backstop. The window bounds line COUNT, not line WIDTH, and a few
            # corpus files carry very long lines. Drop the overflow rather than
            # hand the trainer an example it will truncate from the right —
            # losing the answer — which is the failure this whole pass exists to
            # remove. Dropping is visible in the count below; truncation is not.
            kept = [e for e in examples if example_chars(e) <= args.max_example_chars]
            oversized += len(examples) - len(kept)
            examples = kept
            target_eval = goes_to_eval(f"corpus:{m.app_key}")
            for ex in examples:
                (feval if target_eval else ftrain).write(
                    json.dumps(ex, ensure_ascii=False) + "\n"
                )
                by_kind[ex["kind"]] = by_kind.get(ex["kind"], 0) + 1
                if target_eval:
                    eval_count += 1
                else:
                    train_count += 1

    print()
    print(f"Holes breaking the build : {breaking}/{len(results)} "
          f"({100 * breaking / max(1, len(results)):.0f}%)")
    if oversized:
        print(f"Dropped (oversized)      : {oversized} example(s) over "
              f"{args.max_example_chars} chars")
    report_lengths(args.out_train, args.out_eval)
    print(f"Train examples   : {train_count}  ->  {args.out_train}")
    print(f"Eval examples    : {eval_count}  ->  {args.out_eval}")
    print(f"By kind          : {by_kind}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
