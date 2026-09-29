// Main — starts the compiler at the directory's first entry, and steps aside.
// The program ends when the last actor stops: `Compiler`, after its last
// section is printed.

mod Main

actor Main {
  fn spawn() -> Unit {
    let compiler: ActorRef<Compiler::Compiler> = Actor::start::<Compiler::Compiler>();
    compiler.send(Compiler::Next { from: 0 });
    stop();
  }
}
