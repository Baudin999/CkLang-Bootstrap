// Terminal.ck — the effect a program talks to the person running it with. `Console::line(text)` writes the text and
// then a line break. Only a function whose row names `Console` calls it. Its provider is StdioConsole.ck, whose mock a
// test's run calls in its place.

mod Terminal

effect Console {
   fn line(text: String) -> Unit
}
