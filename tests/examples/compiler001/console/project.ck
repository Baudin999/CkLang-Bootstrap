// console — the terminal as a library: `effect Terminal` and the actor that
// provides it. It knows nothing about the program that depends on it, which
// is why it is a unit of its own and not a folder of one app. Its modules are
// named from outside as `console::Terminal` and `console::Console`.

mod Project

const name: String = "console";
const deps: List<String> = [];
