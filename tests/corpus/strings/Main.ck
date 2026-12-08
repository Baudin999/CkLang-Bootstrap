mod Main

// main splits "the quick brown fox" on spaces and writes its four words, one line each. It writes "stressed" reversed,
// "hello" and "world" joined with a space, and then "abcdef" extended by "gh", which fits its two free slots, and by
// "ghi", which does not fit them and leaves it as it was.
// It answers the o's of the text, 2: one in "brown" and one in "fox".
// prints: the
// prints: quick
// prints: brown
// prints: fox
// prints: desserts
// prints: hello world
// prints: abcdefgh
// prints: abcdef
// returns: 2
fn main() effect Console -> Int {
    let text: String = "the quick brown fox";
    let found: List<String, 32> = Strings::words(text);
    for word in found {
        Console::line(word);
    }
    Console::line(Strings::reverse("stressed"));
    Console::line(Strings::sentence("hello", "world")::<String>);
    Console::line(Strings::extend("abcdef", "gh")::<String>);
    Console::line(Strings::extend("abcdef", "ghi")::<String>);
    Strings::count(text, 111)
}
