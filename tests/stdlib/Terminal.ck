// Terminal.ck — the hints of the errors a read of `Console` answers, which Terminal.ckh declares.

mod Terminal

impl Error<EndOfInput> {
   fn hint(e: EndOfInput) -> String = "the input ended, and no line was left to read"
}

impl Error<LineTooLong> {
   fn hint(e: LineTooLong) -> String = "the line is longer than the string it was read into holds"
}
