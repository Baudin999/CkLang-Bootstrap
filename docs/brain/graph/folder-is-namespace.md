---
kind: idea
subjects: [namespace, module, folders]
named-by: user
born: 2026-12-09
session: e90d9dac-9170-42ab-8dd5-3ebd20114c3f
---
# A folder is part of the module's name: the namespace

A project's source can live in folders. The folder path becomes part of the module's name, and the user calls that
path literally the "namespace". A file declares only its own short name: `Game/Net/Bla.ck` starts with `mod Bla` and
is reached as `Game::Net::Bla`, and the folders supply `Game::Net`.

A file named like its folder is that folder's own module. `Game/Net/Socket/Socket.ck` with a function `foo` is called
as `Game::Net::Socket::foo()`. Any other file in that folder takes the full path: `Game/Net/Socket/Bla.ck` is
`Game::Net::Socket::Bla::bar()`.

Inside a namespace, a module reaches its neighbours in the same folder by their short name: code in `Game/Net` writes
`Socket`, not `Game::Net::Socket`.

Two names never collide quietly. A root `Game.ck` next to `Game/Game.ck` is a compile error, and so is a `Bla`
declared in `Socket.ck` next to a `Bla.ck` in the same folder: `Game::Net::Socket::Bla` always means one thing.

Today the compiler reads only the files directly in the project folder and a module is one flat name, so this is not
built yet.

## Edges
- relates-to -> header-const-is-public
