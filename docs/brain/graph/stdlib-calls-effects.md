---
kind: information
subjects: [stdlib, effects-and-config]
named-by: user
born: 2026-12-10
session: a08a6989-c588-447a-ab92-436617f93421
---
# Stdlib modules can call effect operations, checked once and wired to the config's provider at build

A stdlib function may call an effect's operation under the same rules as project code: it names the effect in its
row, and the config chooses the provider. The stdlib is still checked once, against the effect's declaration, as
RoundRobin is checked against Roster<Listed>; each program's build wires the config's provider, or the mock in a
test's run, into the call. So Http.ck can own `send` and the listening loop through `Transport`, and a socket
provider takes the pipe provider's place in config.dev.ck without a change to the compiler.

## Why
In the user's words, "of course stdlib modules can call stdlib modules". Without it the compiler has to write every
call to an effect the stdlib needs, which is a helper standing in for what the language should carry.

## Edges
- refines -> stdlib-holds-foundations
- refines -> stdlib-checked-once
- relates-to -> effects-injected
