# nested-list-append

Lists within lists are allowed, so appending to lists within lists is allowed: l with mut l[0][1] ++ [2]; we have no lens yet

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- closes -> ckc-append-to-slot-refused
- refines -> no-append-to-iterated
