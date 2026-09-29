// Program — how many instances of each stateful provider this program runs.
// `Console` provides `Terminal` and holds a line between calls, so it needs
// exactly one: zero would leave `Terminal` unanswered, two would tie.

mod Program

const instances: List<Tuple<TypeRef, Int>> = [
  (| console::Console::Console, 1 |)
];
