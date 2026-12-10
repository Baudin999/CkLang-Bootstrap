# Examples

Little apps we show people. An app lives here only when it builds with this compiler, and `scripts/test.sh` builds
every one of them. The book's chapter of examples, `book/src/18-examples.md`, shows each app through a link in
`book/listings/18-examples/`, so the gate also runs its tests and holds its run to the lines and the Int its `Main.ck`
pins.

Apps the compiler cannot build yet wait in `tests/examples_parked` until they do.
