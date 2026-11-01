# Parked examples

Apps that wait until the compiler builds them. Nothing runs them. An app moves to `tests/examples` when it builds.

- `compiler001` declares an `actor`, which the parser does not deliver.
- `reading_files` declares a `test` block inside an effect provider, which the parser does not deliver, and reads files
  through effects and providers.
