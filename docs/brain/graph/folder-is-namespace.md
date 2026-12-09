---
kind: idea
subjects: [namespace, module, folders]
named-by: user
born: 2026-12-09
session: e90d9dac-9170-42ab-8dd5-3ebd20114c3f
---
# A folder is part of the module's name: the namespace

A project's source can live in folders. The folder path becomes part of the module's name, and the user calls that
path literally the "namespace": a module in `Game/Net/Socket.ck` is reached as `Game::Net::Socket`. Today the compiler
reads only the files directly in the project folder and a module is one flat name, so this is not built yet.

## Edges
- relates-to -> header-const-is-public
