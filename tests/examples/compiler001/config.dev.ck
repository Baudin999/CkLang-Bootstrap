// config.dev.ck — which provider answers each effect in the dev environment.
// Resolution only, at compile time: `Effect <- Provider`.

config {
  compiler::Sources  <- compiler::FileSystem
  console::Terminal  <- console::Console
}
