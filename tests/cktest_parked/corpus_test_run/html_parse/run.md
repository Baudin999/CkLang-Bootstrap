# Run — html_parse

Carried over from the retired `html_parse_run.rs`, which asserted this by hand.

The **`html_parse` exploration** gate: the closed HTML v0 subset of
`plan_ui_html.md` §1 parsed to a FLAT, BOUNDED node table in PURE CkLang
with ZERO actor machinery and ZERO new floor surface — the `RouteParser`
discipline (span-based single pass, `while<N>` ceilings, no `/`/`%`,
caller-owned regions) applied to a component's markup. It proves
`plan_ui_html.md` §0 on today's compiler: markup parses ONCE into a table
of bounded records — no DOM, no tree objects, no pointers, only indices
and spans.

The stone parses
`<div class="tree"><span>a.ck</span><span>b.ck</span><p>ok</p></div>`
and asserts the table SHAPE (seven nodes, kinds, parent links) and the
spans BYTE-FOR-BYTE ("div", "tree", "a.ck", "b.ck", "ok"); then parses
the unclosed `<div><span></span>` and asserts the NEGATIVE error code
(malformed source is an error value, never a crash — the
`plan_actor_networking` §3a split applied to source text). Distinct exit
codes (10..17) name the failing check:

- `html_parse` → **exit 42**: every shape + span + error-code check held.

Freestanding "Done when" properties mirror `messaging_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
