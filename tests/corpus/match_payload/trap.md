# Traps — match_payload

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. The **front-end** (parse + resolve, what this file reconciles
against) is clean — the empty `​```trap` block below means "checked, currently
clean". The app still cannot RUN: the run path's project-global typecheck
rejects the called payload-variant construction `Maybe::Some(42)` with
**E0704** ("callee is not a function") because `synth_variant_ref` types a
payload variant as its nominal record type, not a constructor `Fn` — the
`lowering.md` LC-cascade's front-end prerequisite ("`data`-constructor
typing"), and payload-variant lowering itself is **LC5**.

This app is the LC5 gate fixture (`snake.md` Rung-0 in-flight stone): payload
construction + payload `match` destructure → exit 42. When the TY-prereq +
LC5 land, delete this trap.md, write `match_payload_run.rs`, and add
`match_payload` to `RUNTIME_TESTED`.

### Main.ck

```trap
```
