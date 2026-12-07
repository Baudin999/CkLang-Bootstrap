using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The hand-written core lexer. It turns a source file into tokens that keep every byte as text or trivia. It reports
/// the first character it cannot lex into the sink and stops there.
/// </summary>
public sealed class CoreLexer(SourceText source, LexerRules rules, ErrorSink sink)
{
    /// <summary>A backslash and the character it escapes.</summary>
    private const int EscapeLength = 2;

    private readonly string _text = source.Text;
    private int _at;
    private string? _decoded;
    private uint? _scalar;

    /// <summary>Every token of <paramref name="source"/>; a refusal stops the lexer with a <see cref="ReportedRefusal"/>.</summary>
    public static IReadOnlyList<Token> Lex(SourceText source, LexerRules rules, ErrorSink sink) => new CoreLexer(source, rules, sink).LexAll(int.MaxValue);

    /// <summary>The first <paramref name="count"/> tokens of <paramref name="source"/>, or all of them when it has fewer.</summary>
    public static IReadOnlyList<Token> LexFirst(SourceText source, LexerRules rules, ErrorSink sink, int count) => new CoreLexer(source, rules, sink).LexAll(count);

    private List<Token> LexAll(int count)
    {
        var tokens = new List<Token>();
        Token token;
        do
        {
            token = Next();
            tokens.Add(token);
        }
        while (token.Kind != TokenKind.EndOfFile && tokens.Count < count);

        return tokens;
    }

    private Token Next()
    {
        var leadingStart = _at;
        SkipTrivia();
        var trivia = _text[leadingStart.._at];
        var start = _at;
        if (_at >= _text.Length)
        {
            return new Token(TokenKind.EndOfFile, trivia, leadingStart, string.Empty, new TextSpan(start, start));
        }

        var kind = Classify(_text[_at]);
        var token = new Token(kind, trivia, leadingStart, _text[start.._at], new TextSpan(start, _at), _decoded, _scalar);
        (_decoded, _scalar) = (null, null);
        return token;
    }

    private TokenKind Classify(char c)
    {
        if (char.IsAsciiLetter(c) || c == Syntax.Underscore)
        {
            _at = WordEnd(_at);
            return TokenKind.Identifier;
        }

        if (char.IsAsciiDigit(c))
        {
            var start = _at;
            _at = WordEnd(_at);
            var fraction = FractionLiterals.Continues(_text, start, _at);
            if (fraction)
            {
                _at = WordEnd(_at + 1);
            }

            var text = _text[start.._at];
            if ((fraction ? FractionLiterals.Refusal(text) : IntegerLiterals.Refusal(text)) is var (message, help, code))
            {
                throw sink.Refuse(source.Place(new TextSpan(start, _at)), message, help, code);
            }

            return fraction ? TokenKind.Fraction : TokenKind.Integer;
        }

        if (c == Syntax.Quote)
        {
            LexString();
            return TokenKind.String;
        }

        if (c == Syntax.Apostrophe)
        {
            LexChar();
            return TokenKind.Char;
        }

        var glyph = rules.GlyphAt(_text, _at);
        if (glyph is null && !rules.SplitsUnknown)
        {
            throw sink.Refuse(source.Place(new TextSpan(_at, _at + 1)),
                $"the character `{c}` starts no token",
                "Remove it, or check for a typo. An operator symbol exists only when the stdlib's Operators.ck declares it.", ErrorCodes.StartsNoToken);
        }

        _at += glyph?.Length ?? 1;
        return TokenKind.Punctuation;
    }

    private void LexString()
    {
        var start = Quoted(Syntax.Quote);
        _decoded = Decode(start);
    }

    private void LexChar()
    {
        var start = Quoted(Syntax.Apostrophe);
        _decoded = Decode(start);
        var (value, refusal) = CharLiterals.Read(_decoded);
        if (refusal is var (message, help, code))
        {
            throw sink.Refuse(source.Place(new TextSpan(start, _at)), message, help, code);
        }

        _scalar = value;
    }

    /// <summary>
    /// Scans the literal that opens at the quote <paramref name="quote"/> to the same quote on its line, an escape and the
    /// character it escapes skipped together, and answers where it started. A literal that never closes is refused.
    /// </summary>
    private int Quoted(char quote)
    {
        var start = _at;
        _at++;
        while (_at < _text.Length && _text[_at] != quote && _text[_at] != Syntax.NewLine)
        {
            _at += _text[_at] == Syntax.Escape && _at + 1 < _text.Length && _text[_at + 1] != Syntax.NewLine ? EscapeLength : 1;
        }

        if (_at >= _text.Length || _text[_at] != quote)
        {
            throw sink.Refuse(source.Place(new TextSpan(start, Math.Min(_at, _text.Length))),
                $"this {(quote == Syntax.Quote ? "string" : "char")} literal never closes", $"Close it with `{quote}` on the same line.",
                ErrorCodes.UnterminatedLiteral);
        }

        _at++;
        return start;
    }

    /// <summary>What the literal from <paramref name="start"/> stands for, its escapes read; one that names no character is refused.</summary>
    private string Decode(int start)
    {
        var (text, unknown) = Escapes.Decode(_text[(start + 1)..(_at - 1)]);
        return unknown is { } at
            ? throw sink.Refuse(source.Place(new TextSpan(start + 1 + at.Start, start + 1 + at.End)),
                $"`{_text[(start + 1 + at.Start)..(start + 1 + at.End)]}` is not an escape this compiler knows",
                $"Write {Escapes.Known} inside a literal.", ErrorCodes.UnknownEscape)
            : text;
    }

    private void SkipTrivia()
    {
        while (_at < _text.Length)
        {
            if (char.IsWhiteSpace(_text[_at]))
            {
                _at++;
            }
            else if (string.CompareOrdinal(_text, _at, Syntax.LineComment, 0, Syntax.LineComment.Length) == 0)
            {
                _at = LineEnd(_at);
            }
            else
            {
                return;
            }
        }
    }

    /// <summary>
    /// The end of the word from <paramref name="from"/>: every letter, digit and `_`. A name reads so, and a number, so
    /// `123abc` is one refused token.
    /// </summary>
    private int WordEnd(int from)
    {
        var at = from;
        while (at < _text.Length && IsWordCharacter(_text[at]))
        {
            at++;
        }

        return at;
    }

    private static bool IsWordCharacter(char c) => char.IsAsciiLetterOrDigit(c) || c == Syntax.Underscore;

    /// <summary>Where the line from <paramref name="from"/> ends: its line break, or the end of the file.</summary>
    private int LineEnd(int from)
    {
        var at = _text.IndexOf(Syntax.NewLine, from);
        if (at < 0)
        {
            return _text.Length;
        }

        return at;
    }
}
