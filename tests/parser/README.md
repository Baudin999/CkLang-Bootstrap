# Parser conformance fixtures — the per-topic pattern

Each sub-directory here is one **parser topic** (`record/`, `fn/`, `match/`,
…). The directory name *is* the topic, so fixture filenames never repeat it.
The harness, fixture format, and bless workflow are described in
[`../README.md`](../README.md); this file defines the *coverage bar* every
topic should reach.

`record/` is the worked reference. Bring the other topics up to the same shape
before treating them as complete.

## The bar: one case per file, happy + every emitted diagnostic

A topic is "coherent and complete" when:

1. **One case per file.** Each `.cktest` exercises exactly one shape or one
   error. No grab-bag fixtures.
2. **Naming.** Lowercase, descriptive, `snake_case`, no topic prefix — the
   directory already says `record`. Name by *shape* for happy cases
   (`single_field.cktest`, `nested_type.cktest`) and by *fault* for error
   cases (`missing_brace.cktest`, `field_no_colon.cktest`).
3. **Happy cases cover the real shapes** the grammar accepts — for `record`:
   empty body, single field, multiple fields, generic params, `composes`,
   path-typed field, nested/qualified type. One fixture each.
4. **Error cases cover every diagnostic the parser can actually emit** for the
   topic — no more, no fewer. Do *not* invent error cases: grep the parser for
   the topic's parse function, enumerate the `E####` codes it (and its
   callees) emit, and write one fixture per distinct code. The blessed
   `# expected: diagnostics` section is the proof the code really fires.
5. **No invented syntax.** Every page must be plausible, *valid* CkLang surface
   per `../../CLAUDE.md` and `docs/` — even when the parser would accept a
   shape that a later pass rejects. (Example: a bare `List<T>` parses, but the
   bounded-collections lock means it is never valid CkLang, so a fixture writes
   `List<Net::Host, 8>` — the size is a positional type-level arg, not a
   `(N)` suffix.)

## How to build a topic's fixtures

```sh
# 1. Enumerate the diagnostics from the parser source — do not guess.
rg 'E0[0-9]{3}' src/rust/crates/ck_parser/src/<topic>.rs   # + its callees

# 2. Write the page-only fixtures (just the `# page:` blocks).
$EDITOR tests/parser/<topic>/<name>.cktest

# 3. Bless: generate the `# expected: tokens` / `cst` / `diagnostics` sections.
cd src/rust && CK_BLESS=1 cargo test --test conformance -p ck_driver

# 4. Eyeball every blessed section. Confirm each error fixture's
#    `# expected: diagnostics` shows the code you intended. Then:
cd src/rust && cargo test --test conformance -p ck_driver   # must pass clean
git add tests/parser/<topic>/
```

A `record` fixture carries three blessed sections — `# expected: tokens`,
`# expected: cst`, and `# expected: diagnostics`. Bless produces all three; the
plain test asserts them byte-for-byte.

Every error fixture additionally carries a **`# trap`** block — hand-authored
`E####: line, col` lines reconciled strict-exhaustively against the actual
diagnostics (see [`../README.md`](../README.md)). It is authored intent, never
blessed, so it states *which* diagnostic the fixture exists to provoke and
survives byte-offset churn. Coexists with the blessed snapshot until the
`Testing::trap<Diagnostic>` migration (T2) retires the latter.

## `record/` — the reference set

Reachable diagnostics (from `parse_record_decl` and its callees
`parse_generic_params`, `parse_composes_clause`, `parse_record_body`,
`parse_record_field`, `parse_type_expr`/`parse_generic_args` in
`ck_parser/src/lib.rs` and `type_expr.rs`):

| Code | Meaning | Fixture |
|---|---|---|
| E0014 | expected record name after `record` | `missing_name` |
| E0015 | expected `{` after record header | `missing_brace` |
| E0016 | expected `}` to close record body (EOF) | `unclosed` |
| E0017 | expected field name (identifier) or `}` | `bad_field_token` |
| E0018 | expected `:` after field name | `field_no_colon` |
| E0019 | expected type | `field_missing_type` |
| E0020 | expected `>` to close generic list | `unterminated_generics` |
| E0021 | expected identifier in composes clause | `composes_missing_name` |
| E0022 | expected generic parameter name | `generic_missing_param` |

Happy shapes: `empty`, `single_field`, `multiple_fields`, `generic_params`,
`composes`, `path_field`, `nested_type`.

Every code the record grammar can emit has a fixture; there are no record
diagnostics left uncovered.
