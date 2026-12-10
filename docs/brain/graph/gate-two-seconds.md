---
kind: information
subjects: [tooling-and-tests, gate-time-budget, gate-verbose]
named-by: user
born: 2026-12-09
session: 10a82cde-83ca-4929-9e9d-d5a325e0158e
---
# The gate aims at 2 seconds after its build, and --verbose shows where its time goes

The gate's time budget: it aims to give its verdict at most 2 seconds after its compile of ckc ends; that compile is
not counted. It prints that time on every run. Run with `--verbose`, the gate prints its breakdown under `== time`:
each step with its wall time and the load it started at, each compile phase of `ckc test` summed over every test, and
the slowest tests and book commands. `ckc run`'s own report is a separate thing. No check is dropped or loosened to
buy time.

## Why
A gate that took minutes held every change back; the user wants it fast. Without the gate's own breakdown, every cut
was measured with probes added by hand and thrown away before each commit.

## Edges
- refines -> one-gate-script
- relates-to -> ckc-run-report
- relates-to -> stdlib-checked-once
