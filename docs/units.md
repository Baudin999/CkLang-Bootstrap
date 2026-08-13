# Units

**Status: commissioned design, nothing ratified, nothing built.** Every decision
below carries `PROPOSED` in its own source (`plan_units.md:3-4,194-202`) and the
implementation is deliberately parked (`plan_units.md:180-190`). Nothing of it
exists in `Types.ck` today — the only units-adjacent content there is the
`Length — ROSTER STUB` note (`Types.ck:348-351`).

There is therefore no IST section: probe before asserting anything.

---

## SOLL (proposed)

### The one governing rule

> Every scale of one dimension NORMALIZES to that dimension's single base
> representation at literal-fold time (compile time). At runtime there is only
> the base type. — `plan_units.md:18-20`

### The proposed roster

- `Distance = i64` millimetres, `DataSize = i64` bytes, both
  `composes Literal, Add, Sub, Ord, Equals, Show`. — `plan_units.md:55-56`
- The IEC binary family (`B`/`KiB`/`MiB`/`GiB`, 1024-based) ships with honest
  names; the SI decimal family (`kB`/`MB`/`GB`) is designed-compatible but gated
  on an owner yes; `Kb`/`Mb` are rejected as ambiguous. — `plan_units.md:130-138`
- Cross-dimension operations never type: `Distance + DataSize` and
  `Distance + TimeSpan` have no coherence row. — `plan_units.md:71-72`
- Compound literals (`2km300m`) are allowed, descending, each unit at most once,
  mirroring the `TimeSpan` grammar shape. — `plan_units.md:202`

---

## Open (owner) — all of it

1. All seven ledger rows are `PROPOSED`, not ratified. `plan_units.md:194-202`
2. **OWNER FORK, unresolved:** the `m` marker stays `TimeSpan`'s (minutes);
   metres' bare-`m` spelling needs a call (`min` vs no bare `m`).
   `plan_units.md:158-164,199`
3. Whether the SI decimal family ships at all. `plan_units.md:135-138`
4. The whole implementation is blocked on the literal-engine debts recorded in
   [literals.md](literals.md) — the optional-capture fold (#71) and the
   matcher's inability to consume a unit letter inside a capture.
   `plan_units.md:142-169`

Note for the reader: `plan_units.md` declared itself live design while
`CLAUDE.md` §6 declares every plan but the three named ones historical. That
tension is why this material is here as a marked proposal rather than as law.
