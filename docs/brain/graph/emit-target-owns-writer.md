# emit-target-owns-writer

EmitTarget owns the writer and builds Addresses from it: one writer; emitters read target.Writer and target.Addresses, no copied fields

- Kind: decision
- Named-by: claude
- Born: 2026-10-07
- Session: e12ec965-c196-4fd4-8571-17e3f73359b3

## Edges
- closes -> emit-target-writer-twice
- closes -> emit-target-unpacked
- built -> commit:a4d663c9
