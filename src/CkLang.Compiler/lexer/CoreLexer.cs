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

    /// <summary>Where the suffix glued after the number just read ends, so the next token is that suffix; null when none is.</summary>
    private int? _suffixEnd;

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
        if (_suffixEnd is { } end)
        {
            return Suffix(end);
        }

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

    /// <summary>The suffix glued after the number just read, as `%` of `12%`, up to <paramref name="end"/>: no trivia stands between them.</summary>
    private Token Suffix(int end)
    {
        var start = _at;
        _at = end;
        _suffixEnd = null;
        return new Token(TokenKind.Marker, string.Empty, start, _text[start..end], new TextSpan(start, end));
    }

    private TokenKind Classify(char c)
    {
        if (char.IsAsciiLetter(c) || c == Syntax.Underscore)
        {
            var start = _at;
            _at = WordEnd(_at);
            if (rules.IsOperator(_text[start.._at]))
            {
                return TokenKind.Punctuation;
            }

            if (string.CompareOrdinal(_text, start, Syntax.DeriveAll, 0, Syntax.DeriveAll.Length) == 0)
            {
                _at = start + Syntax.DeriveAll.Length;
                return TokenKind.DeriveAll;
            }

            var prefix = MarkedLiterals.WordPrefix(_text[start.._at]);
            if (prefix > 0 && FractionLiterals.Continues(_text, start + prefix, _at))
            {
                _at = start + prefix;
                return TokenKind.Marker;
            }

            return TokenKind.Identifier;
        }

        if (char.IsAsciiDigit(c))
        {
            return LexNumber();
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
        var prefixEnd = MarkedLiterals.PrefixEnd(_text, _at, rules);
        if (prefixEnd > _at)
        {
            var bodyEnd = WordEnd(prefixEnd);
            RefuseIfAny(MarkedLiterals.BodyRefusal(_text[_at..bodyEnd], _text[prefixEnd..bodyEnd]), _at, bodyEnd);
            _at = prefixEnd;
            return TokenKind.Marker;
        }

        if (glyph is null && !rules.SplitsUnknown)
        {
            throw sink.Refuse(source.Place(new TextSpan(_at, _at + 1)),
                $"the character `{c}` starts no token",
                "Remove it, or check for a typo. An operator symbol exists only when the stdlib's Operators.ck declares it.", ErrorCodes.StartsNoToken);
        }

        _at += glyph?.Length ?? 1;
        return TokenKind.Punctuation;
    }

    /// <summary>
    /// A number: a fractional literal, `2.5`, or an integer, `12`, `0xFF` or `0b1010`. A decimal number, fractional or
    /// not, may have a suffix glued after its digits, `12%` or `1.5km`, which <see cref="MarkedLiterals"/> says where it
    /// ends, knowing no claim; the suffix is the next token.
    /// </summary>
    private TokenKind LexNumber()
    {
        var start = _at;
        _at = WordEnd(_at);
        var kind = TokenKind.Integer;
        if (FractionLiterals.Continues(_text, start, _at))
        {
            _at = MarkedLiterals.BodyEnd(_text, _at + 1);
            RefuseIfAny(FractionLiterals.Refusal(_text[start.._at]), start, _at);
            kind = TokenKind.Fraction;
        }
        else
        {
            var word = _text[start.._at];
            if (!IntegerLiterals.IsDecimal(word))
            {
                RefuseIfAny(IntegerLiterals.Refusal(word), start, _at);
                var suffixEnd = MarkedLiterals.SuffixEnd(_text, _at, rules);
                if (suffixEnd > _at)
                {
                    RefuseIfAny(MarkedLiterals.BodyRefusal(_text[start..suffixEnd], word), start, suffixEnd);
                }

                return TokenKind.Integer;
            }

            _at = MarkedLiterals.BodyEnd(_text, start);
            RefuseIfAny(IntegerLiterals.Refusal(_text[start.._at]), start, _at);
        }

        var end = MarkedLiterals.SuffixEnd(_text, _at, rules);
        if (end > _at)
        {
            _suffixEnd = end;
        }

        return kind;
    }

    /// <summary>Throws <paramref name="refusal"/>, where a number is malformed, at the number from <paramref name="start"/> to <paramref name="end"/>.</summary>
    private void RefuseIfAny((string Message, string Help, string Code)? refusal, int start, int end)
    {
        if (refusal is var (message, help, code))
        {
            throw sink.Refuse(source.Place(new TextSpan(start, end)), message, help, code);
        }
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
    /// `0xFFg` is one refused token, and `123abc` the integer `123` and its marker `abc`.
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
