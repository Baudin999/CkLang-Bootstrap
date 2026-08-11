#!/usr/bin/env python3
"""Build QLoRA fine-tuning pairs from the two distinct CkLang sources.

The repo holds two kinds of CkLang under `tests/`, and they teach opposite
things — conflating them was the old pipeline's bug:

  - `tests/corpus/**`  — real, COMPLETE, VALID apps in the full intended
                         language (greeter / todo / route / calc / counter /
                         helloWorld / stdlib / types). Whole multi-file
                         programs with headers, manifests, and configs. This
                         is the only place that shows what idiomatic CkLang
                         looks like. It is the source for *writing* code.
  - `tests/**/*.cktest` — conformance FIXTURES: tiny single-behavior snippets,
                         most of them DELIBERATELY INVALID (an unterminated
                         string, a duplicate binding, an undeclared name). Each
                         pairs a fragment with the exact diagnostics the
                         compiler must emit. This is the source for *diagnosing*
                         code — never for writing it.

The old builder walked `.cktest` only, emitted a `code-gen` pair for every
fixture's first page regardless of validity, and never read the corpus at all —
so it trained the model that malformed fragments are canonical CkLang and never
showed it a single real program. This builder fixes both:

  - "code-gen"          — from corpus module files (`.ck` / `.ckh`). Prompt
                          names the app, the file, its role, and its siblings;
                          response is the whole file. Valid programs only.
  - "impl-from-header"  — from corpus `.ckh` + `.ck` pairs (route / calc):
                          prompt is the header, response is the implementation.
                          Teaches the header/impl split directly.
  - "diagnostics"       — from `.cktest` fixtures: prompt shows the code (all
                          pages), response is the `# expected: diagnostics`
                          body in canonical compiler format. `(none)` is kept
                          as a negative example so the model learns valid code
                          emits nothing rather than hallucinating errors.

Two JSONL files come out:
  - corpus.jsonl       — ~90% training set
  - corpus.eval.jsonl  — ~10% held-out evaluation set

The split is deterministic per *unit* (a corpus app dir, or a fixture path)
via sha1 mod 100, so re-runs are byte-identical and the eval set never leaks.
Keying corpus examples on the whole app dir keeps an app's sibling files on the
same side of the split — a code-gen prompt lists siblings, so splitting per
file would leak structure across the train/eval boundary.

Each line is an OpenAI-style chat record:
  {"messages": [system, user, assistant], "source_fixture": "...", "kind": "..."}

Pure stdlib. No deps. Run via `uv run python python/build_corpus.py` from
`scripts/training/`, or via `./build-corpus.sh`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from dataclasses import dataclass
from pathlib import Path

from oracle import CORPUS_STDLIB, app_checks_clean, compiler_path

SYSTEM_PROMPT = (
    "You are an expert in CkLang, a statically-typed, AI-first programming "
    "language. CkLang is manifest-typed (every type is visible in the syntax), "
    "actor-based, with explicit effect rows, no GC, bounded collections, and a "
    "four-failure-mode error model (happy / error / invalid-state / panic). One "
    "module per file; module files are PascalCase and start with `mod <Name>`. "
    "Be precise and prefer the canonical form."
)

REPO_ROOT = Path(__file__).resolve().parents[3]
TESTS_DIR = REPO_ROOT / "tests"
CORPUS_DIR = TESTS_DIR / "corpus"
OUT_DIR = REPO_ROOT / "scripts" / "training"

EVAL_FRACTION = 0.10

# Corpus files that are not CkLang source, so never code-gen targets.
CORPUS_NON_SOURCE = {".md", ".env", ".dev"}  # README.md, trap.md, .env.dev


# --------------------------------------------------------------------------- #
# Split                                                                        #
# --------------------------------------------------------------------------- #

def goes_to_eval(unit_key: str) -> bool:
    """Deterministic ~10% hold-out, keyed on a stable per-unit identity."""
    h = int.from_bytes(hashlib.sha1(unit_key.encode("utf-8")).digest()[:8], "big")
    return (h % 100) < int(EVAL_FRACTION * 100)


def make_example(messages: list[dict], source: Path, kind: str) -> dict:
    return {
        "messages": [{"role": "system", "content": SYSTEM_PROMPT}, *messages],
        "source_fixture": source.relative_to(REPO_ROOT).as_posix(),
        "kind": kind,
    }


# --------------------------------------------------------------------------- #
# Corpus apps -> code-gen + impl-from-header                                   #
# --------------------------------------------------------------------------- #

def is_corpus_source(path: Path) -> bool:
    """True for the CkLang files in the corpus we want to learn to write."""
    return path.suffix in {".ck", ".ckh"} and path.suffix not in CORPUS_NON_SOURCE


def file_role(path: Path) -> str:
    """A short, programmatic description of what kind of corpus file this is."""
    if path.suffix == ".ckh":
        return "the module header (public API: types and `fn` signatures, no bodies)"
    name = path.name
    if name == "project.ck":
        return "the project manifest (`mod Project`: name and deps)"
    if name.startswith("config.") and name.endswith(".ck"):
        return "the provider-resolution config (`config { Effect <- Provider }`)"
    return "a module"


def corpus_apps(corpus_dir: Path) -> list[tuple[str, list[Path]]]:
    """Group corpus source files by their immediate app directory.

    Returns (app_key, sorted_source_files) for each app dir that holds at
    least one CkLang source file. `app_key` is the dir path relative to the
    corpus root and is the split unit.
    """
    by_dir: dict[Path, list[Path]] = {}
    for path in sorted(corpus_dir.rglob("*")):
        if path.is_file() and is_corpus_source(path):
            by_dir.setdefault(path.parent, []).append(path)
    apps: list[tuple[str, list[Path]]] = []
    for app_dir in sorted(by_dir):
        key = app_dir.relative_to(corpus_dir).as_posix()
        apps.append((key, sorted(by_dir[app_dir])))
    return apps


#: Longest whole-file example, in characters (~3.6 chars/token for CkLang, so
#: roughly a 1000-token budget once the prompt boilerplate is counted).
#:
#: Whole-file code-gen over a 500-line module is a bad example twice over. It
#: blows past any `max_seq_length` — the corpus holds files of 17k+ tokens, and
#: truncation cuts from the RIGHT, discarding the answer — and the task itself
#: is not learnable or useful: nobody writes a 500-line module from a one-line
#: prompt. Those files are far better taught by `build_infill.py`, which shows a
#: window and asks for the part that is missing. So code-gen keeps the files
#: where the whole-file task is honest, and leaves the rest to infill.
MAX_WHOLE_FILE_CHARS = 3600


def examples_for_app(app_key: str, files: list[Path]) -> list[dict]:
    out: list[dict] = []
    app = app_key.split("/")[0]
    names = [f.name for f in files]

    for path in files:
        source = path.read_text(encoding="utf-8")
        if not source.strip():
            continue
        if len(source) > MAX_WHOLE_FILE_CHARS:
            continue
        siblings = [n for n in names if n != path.name]
        sib = (
            " The app's other files are: " + ", ".join(f"`{n}`" for n in siblings) + "."
            if siblings else ""
        )
        out.append(make_example(
            [
                {
                    "role": "user",
                    "content": (
                        f"Write `{path.name}`, {file_role(path)}, for the "
                        f"CkLang `{app}` app.{sib} Use the full intended "
                        "CkLang. Output only the file's contents, no commentary."
                    ),
                },
                {"role": "assistant", "content": source},
            ],
            path,
            kind="code-gen",
        ))

    # Header/impl pairs: given the `.ckh`, write the matching `.ck` body file.
    by_stem: dict[str, dict[str, Path]] = {}
    for path in files:
        by_stem.setdefault(path.stem, {})[path.suffix] = path
    for stem, pair in by_stem.items():
        header, impl = pair.get(".ckh"), pair.get(".ck")
        if header is None or impl is None:
            continue
        header_src = header.read_text(encoding="utf-8")
        impl_src = impl.read_text(encoding="utf-8")
        if not header_src.strip() or not impl_src.strip():
            continue
        # Both halves ride in one example, so the pair shares the budget.
        if len(header_src) + len(impl_src) > MAX_WHOLE_FILE_CHARS:
            continue
        out.append(make_example(
            [
                {
                    "role": "user",
                    "content": (
                        f"Here is the CkLang module header `{header.name}` for "
                        f"the `{app}` app:\n\n```cklang\n{header_src}\n```\n\n"
                        f"Write `{impl.name}`, the implementation file carrying "
                        "the bodies for every signature this header declares. "
                        "Output only the file's contents."
                    ),
                },
                {"role": "assistant", "content": impl_src},
            ],
            impl,
            kind="impl-from-header",
        ))

    return out


# --------------------------------------------------------------------------- #
# .cktest fixtures -> diagnostics                                              #
# --------------------------------------------------------------------------- #

@dataclass(frozen=True)
class Section:
    directive: str  # e.g. "page: /src/main.ck", "expected: diagnostics"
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
            or stripped == "# trap"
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


def all_pages(fixture: Fixture) -> list[tuple[str, str]]:
    """Every `# page:` section as (page_path, source), in order."""
    pages: list[tuple[str, str]] = []
    for s in fixture.sections:
        if s.directive.startswith("page: "):
            pages.append((s.directive[len("page: "):].strip(), s.body))
    return pages


def expected(fixture: Fixture, kind: str) -> str | None:
    needle = f"expected: {kind}"
    for s in fixture.sections:
        if s.directive == needle:
            return s.body
    return None


def render_pages(pages: list[tuple[str, str]]) -> str:
    """Render one or more fixture pages as labelled fenced code blocks."""
    blocks = []
    for page_path, source in pages:
        blocks.append(f"`{page_path}`:\n\n```cklang\n{source}\n```")
    return "\n\n".join(blocks)


def examples_for_fixture(fixture: Fixture) -> list[dict]:
    pages = [(p, s) for (p, s) in all_pages(fixture) if s.strip()]
    if not pages:
        return []
    diags = expected(fixture, "diagnostics")
    if diags is None:
        return []  # not a diagnostics fixture (e.g. lexer token / cst goldens)

    intro = (
        "The following CkLang file contains:"
        if len(pages) == 1
        else "The following CkLang files make up a project:"
    )
    return [make_example(
        [
            {
                "role": "user",
                "content": (
                    f"{intro}\n\n{render_pages(pages)}\n\n"
                    "List the diagnostics the CkLang compiler emits, in the "
                    "canonical compiler format. If there are none, answer "
                    "exactly `(none)`."
                ),
            },
            {"role": "assistant", "content": diags},
        ],
        fixture.path,
        kind="diagnostics",
    )]


# --------------------------------------------------------------------------- #
# Driver                                                                       #
# --------------------------------------------------------------------------- #

def main() -> int:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--tests", type=Path, default=TESTS_DIR,
                   help="Root of .cktest fixtures.")
    p.add_argument("--corpus", type=Path, default=CORPUS_DIR,
                   help="Root of the real example-app corpus.")
    p.add_argument("--out-train", type=Path, default=OUT_DIR / "corpus.jsonl")
    p.add_argument("--out-eval", type=Path, default=OUT_DIR / "corpus.eval.jsonl")
    p.add_argument("--print-samples", type=int, default=0,
                   help="Pretty-print the first N produced examples for inspection.")
    p.add_argument("--compiler", type=Path, default=None,
                   help="ckc binary for --verify. Defaults to release, then debug, then PATH.")
    p.add_argument("--stdlib", type=Path, default=CORPUS_STDLIB,
                   help="CkLang stdlib root used by --verify.")
    p.add_argument("--no-verify", action="store_true",
                   help="Emit code-gen examples without asking the compiler whether "
                        "the app they come from actually checks clean. Off by "
                        "default: see the note on the verify gate below.")
    args = p.parse_args()

    # (example, unit_key) pairs. unit_key decides the train/eval side.
    pending: list[tuple[dict, str]] = []

    # 1. Corpus apps -> code-gen + impl-from-header. Whole app -> one side.
    #
    # The verify gate: never teach the model to write code the compiler
    # rejects. Some corpus apps are aspirational — the `*_trapped` ones and
    # `types` carry a `trap.md` declaring a known front-end gap, so they use
    # constructs `ckc` does not accept yet. They are legitimate as *compiler*
    # test cases and useless as *writing* examples: a code-gen pair from one
    # teaches a construct that cannot compile. One `ckc check` per app dir
    # (~20 ms release, ~2.5 s for the whole corpus) settles it.
    #
    # `.cktest` diagnostics examples below are deliberately NOT gated: those
    # fixtures are invalid on purpose and are paired with the diagnostics the
    # compiler must emit, which is the opposite lesson and a valid one.
    ckc = None if args.no_verify else compiler_path(args.compiler)
    skipped_apps: list[str] = []
    skipped_examples = 0

    for app_key, files in corpus_apps(args.corpus):
        app_examples = examples_for_app(app_key, files)
        if ckc is not None:
            app_dir = (args.corpus / app_key).resolve()
            if not app_checks_clean(ckc, app_dir, args.stdlib):
                skipped_apps.append(app_key)
                skipped_examples += len(app_examples)
                continue
        for ex in app_examples:
            pending.append((ex, f"corpus:{app_key}"))

    # 2. .cktest fixtures -> diagnostics. The corpus dir is NOT a fixture tree,
    #    so skip anything underneath it (it holds .ck source, not .cktest).
    corpus_resolved = args.corpus.resolve()
    for path in sorted(args.tests.rglob("*.cktest")):
        if corpus_resolved in path.resolve().parents:
            continue
        fixture = Fixture(path, parse_fixture(path.read_text(encoding="utf-8")))
        rel = path.relative_to(args.tests).as_posix()
        for ex in examples_for_fixture(fixture):
            pending.append((ex, f"cktest:{rel}"))

    args.out_train.parent.mkdir(parents=True, exist_ok=True)
    args.out_eval.parent.mkdir(parents=True, exist_ok=True)

    train_count = 0
    eval_count = 0
    by_kind: dict[str, int] = {}
    samples_printed = 0

    with open(args.out_train, "w", encoding="utf-8") as ftrain, \
         open(args.out_eval, "w", encoding="utf-8") as feval:
        for ex, unit_key in pending:
            to_eval = goes_to_eval(unit_key)
            target = feval if to_eval else ftrain
            target.write(json.dumps(ex, ensure_ascii=False) + "\n")
            by_kind[ex["kind"]] = by_kind.get(ex["kind"], 0) + 1
            if to_eval:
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

    print(f"Corpus apps      : {len(corpus_apps(args.corpus))}")
    if ckc is not None:
        print(f"Verify gate      : {ckc}")
        if skipped_apps:
            print(f"  excluded       : {len(skipped_apps)} apps / {skipped_examples} "
                  f"examples that do not check clean")
            for app in skipped_apps:
                print(f"                   - {app}")
        else:
            print("  excluded       : none — every corpus app checks clean")
    else:
        print("Verify gate      : DISABLED (--no-verify)")
    print(f"Examples total   : {train_count + eval_count}")
    print(f"Train examples   : {train_count}  ->  {args.out_train}")
    print(f"Eval examples    : {eval_count}  ->  {args.out_eval}")
    print(f"By kind          : {by_kind}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
