# Traps — match_payload

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. The **front-end** (parse + resolve + typecheck, what this file
reconciles against) is clean — the empty `​```trap` block below means "checked,
currently clean". The called payload-variant construction `Maybe::Some(42)`
now **type-checks**: the callee synthesizes its constructor
`Fn(Int) -> Maybe::Some or Maybe::None` (`ck_types::variant_ctor` — the
`lowering.md` "`data`-constructor typing" precondition, landed 2026-07-02), so
the old E0704 is gone. The app still cannot RUN: the blocker is **LC5
payload-variant lowering** — codegen has no payload-variant layout
(`tag` + payload frame), so `ckc run` fails with a real
`CodegenError::Unsupported` on the payload `match`.

This app is the LC5 gate fixture (`snake.md` Rung-0 in-flight stone): payload
construction + payload `match` destructure → exit 42. When LC5 lands, delete
this trap.md, write `match_payload_run.rs`, and add `match_payload` to
`RUNTIME_TESTED`.

### Main.ck

```trap
```
