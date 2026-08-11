#!/usr/bin/env python3
"""The compiler oracle: the one place that asks `ckc` whether CkLang is valid.

Every consumer in this directory — the corpus builder, the infill generator,
the adapter eval — needs the same question answered ("is this real CkLang?"),
and the cost of answering it differently in three places was paid once already.

# The bug this module exists to prevent

The oracle used to write the generated file to a temp dir as a lone `Main.ck`
and run `ckc check <that file>`. But `ckc check <file.ck>` resolves one module
**in isolation**: every cross-module reference is an undeclared name, and
`--stdlib` is accepted and then ignored. So a valid corpus app scored that way
fails with `E0301: cannot find module or effect \\`Floor\\``:

    ckc check tests/corpus/freestanding_mem/Main.ck --stdlib …  -> exit 1
    ckc check tests/corpus/freestanding_mem        --stdlib …  -> exit 0, clean

Every generation that used the stdlib — that is, every non-trivial program —
was therefore scored `compiled: false`, and the reported compile rate measured
something close to "did the model avoid using the language". A broken verifier
fails *quietly*: it reports 0%, which looks exactly like a bad model. Hence
[`self_test`], which every entry point runs before trusting a number.

The rule: **check a project directory, never a lone file.**

# Baseline-relative scoring

Not every corpus app checks clean. The `*_trapped` apps and `types` carry a
`trap.md` declaring a known front-end gap (7 of 118 at the time of writing).
For those, exit 0 is unreachable regardless of what the model emits, so a flat
"compiled?" bar would charge the model for the compiler's own debt. Callers get
`baseline_compiled` alongside every verdict and count only scorable examples.

Pure stdlib. No third-party imports, no GPU stack — so the self-test runs in a
hook or in CI, not only on the training box.
"""

from __future__ import annotations

import functools
import shutil
import subprocess
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
CORPUS_STDLIB = REPO_ROOT / "tests" / "corpus" / "stdlib"

#: `ckc check` over a cold project is ~20 ms release / ~91 ms debug; a whole
#: corpus sweep is ~2.5 s. 120 s is a hang guard, not a budget.
CHECK_TIMEOUT_S = 120


def compiler_path(requested: Path | None = None) -> str:
    """Locate `ckc`, preferring release.

    Release is tried first purely for speed — a project check costs ~20 ms
    against ~91 ms for the same check in debug, and the oracle runs once per
    example. Both binaries answer identically; only the wall clock differs.

    # Raises
    `SystemExit` if no compiler can be found.
    """
    if requested is not None:
        if not requested.is_file():
            raise SystemExit(f"compiler not found: {requested}")
        return str(requested)
    for profile in ("release", "debug"):
        candidate = REPO_ROOT / "src" / "rust" / "target" / profile / "ckc"
        if candidate.is_file():
            return str(candidate)
    found = shutil.which("ckc")
    if found:
        return found
    raise SystemExit(
        "ckc not found; build it with `cargo build -p ckc` or pass --compiler"
    )


def run_check(compiler: str, target: Path, stdlib: Path | None) -> tuple[int, str]:
    """One `ckc check` over a **project directory**, as (exit code, diagnostics).

    `target` must be a directory. See the module docstring for why a lone file
    is not a valid question to ask.
    """
    command = [compiler, "check", str(target)]
    if stdlib is not None:
        command += ["--stdlib", str(stdlib)]
    result = subprocess.run(
        command, capture_output=True, text=True,
        timeout=CHECK_TIMEOUT_S, check=False,
    )
    return result.returncode, (result.stdout + result.stderr).strip()


def normalize_paths(diagnostics: str, scratch: Path, app_dir: Path) -> str:
    """Rewrite span headers to stable, repo-relative paths.

    Two substitutions, in order. The scratch copy's path is folded back to the
    real app so diagnostics are diffable across runs, then the repo root is
    stripped so they are diffable across *machines* — these strings end up in
    `repair` training prompts, and an absolute path would teach the model
    whoever's home directory happened to build the dataset.
    """
    return (
        diagnostics
        .replace(str(scratch), str(app_dir))
        .replace(str(REPO_ROOT) + "/", "")
    )


@functools.lru_cache(maxsize=None)
def baseline_check(compiler: str, app_dir: Path, stdlib: Path | None) -> tuple[int, str]:
    """The pristine app's own verdict, cached per app directory."""
    return run_check(compiler, app_dir, stdlib)


def app_checks_clean(compiler: str, app_dir: Path, stdlib: Path | None) -> bool:
    """True when the app as it stands on disk checks with zero diagnostics."""
    return baseline_check(compiler, app_dir, stdlib)[0] == 0


def check_in_app(
    source: str, target_file: Path, compiler: str, stdlib: Path | None
) -> dict:
    """Score `source` **in the app it belongs to**, standing in for `target_file`.

    Copy the real app directory, overwrite the one file, check the result. The
    file's siblings, its `project.ck` manifest and the stdlib are all present,
    exactly as they were when the reference answer was written — which is the
    context the prompt describes ("The app's other files are: …").
    """
    app_dir = target_file.parent
    if not app_dir.is_dir():
        return {
            "compiled": False,
            "compiler_exit_code": None,
            "compiler_output": f"oracle: app directory not found for {target_file}",
            "baseline_compiled": False,
            "oracle_applicable": False,
        }

    with tempfile.TemporaryDirectory(prefix="cklang-oracle-") as tmp:
        dest = Path(tmp) / app_dir.name
        shutil.copytree(app_dir, dest)
        (dest / target_file.name).write_text(source + "\n", encoding="utf-8")
        code, diagnostics = run_check(compiler, dest, stdlib)
        diagnostics = normalize_paths(diagnostics, dest, app_dir)

    base_code, _ = baseline_check(compiler, app_dir, stdlib)
    return {
        "compiled": code == 0,
        "compiler_exit_code": code,
        "compiler_output": diagnostics,
        "baseline_compiled": base_code == 0,
        "oracle_applicable": True,
    }


def check_generated(
    source: str, source_fixture: str, compiler: str, stdlib: Path | None
) -> dict:
    """[`check_in_app`] addressed by a repo-relative `source_fixture` path."""
    return check_in_app(source, REPO_ROOT / source_fixture, compiler, stdlib)


def self_test(compiler: str, stdlib: Path | None, examples: list[dict]) -> None:
    """Prove the oracle tells good CkLang from bad — before trusting a number.

    Two assertions, against the first example whose reference app checks clean:

      1. the **reference** answer scores `compiled` — else the oracle rejects
         known-good CkLang (the original bug), and
      2. a **corrupted** answer does not — else it accepts anything.

    # Raises
    `SystemExit` naming which direction failed and what the compiler said.
    """
    for ex in examples:
        if ex.get("kind") not in ("code-gen", "impl-from-header", "infill"):
            continue
        reference = ex["messages"][-1]["content"]
        fixture = ex["source_fixture"]
        good = check_generated(reference, fixture, compiler, stdlib)
        if not good["oracle_applicable"] or not good["baseline_compiled"]:
            continue  # a trapped app proves nothing in either direction
        if not good["compiled"]:
            raise SystemExit(
                f"compiler oracle REJECTS its own reference answer for {fixture} "
                "— the oracle is broken, not the model.\n"
                f"{good['compiler_output']}"
            )
        bad = check_generated(
            reference + "\n@@@ not CkLang @@@\n", fixture, compiler, stdlib
        )
        if bad["compiled"]:
            raise SystemExit(
                f"compiler oracle ACCEPTS corrupted source for {fixture} "
                "— it is not discriminating."
            )
        return
    raise SystemExit(
        "compiler oracle self-test found no example with a clean reference app; "
        "cannot establish that the oracle works."
    )
