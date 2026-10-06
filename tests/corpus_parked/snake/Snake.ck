// Snake — impl: the board vocabulary is pure data with no behaviour, so this
// half of the module carries no bodies. Every type — `Pos`, `Dir`, `Player`,
// `Board`, `Intent`, `Frame`, `GameErr` — is named from World.ck, Rules.ck,
// NetCap.ck, SocketNet.ck and Main.ck, and a regular module publishes exactly
// what its header declares, so all of them live in `Snake.ckh`
// (docs/modules.md · "Two files per regular module"). The domain-only split
// mirrors todo/Todo.ck: the types live in the domain module, the policy and the
// actors live elsewhere.

mod Snake
