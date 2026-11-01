// config.dev.ck — which module provides `File` in the dev environment.
//
// `FileSystem` is the only provider of `File` in this build, so the compiler
// would pick it without this file. Writing it down puts the wiring on the
// page, and it is where a second provider (fixed bytes for a test, say) is
// chosen instead. Resolution only, at compile time: `Effect <- Provider`.

config {
  File <- FileSystem
}
