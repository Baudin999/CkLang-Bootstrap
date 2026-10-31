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

    /// <summary>Every token of <paramref name="source"/>; a refusal stops the lexer with a <see cref="ReportedRefusal"/>.</summary>
    public static IReadOnlyList<Token> Lex(SourceText source, LexerRules rules, ErrorSink sink) => new CoreLexer(source, rules, sink).LexAll();

    private List<Token> LexAll()
    {
        var tokens = new List<Token>();
        Token token;
        do
        {
            token = Next();
            tokens.Add(token);
        }
        while (token.Kind != TokenKind.EndOfFile);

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
        return new Token(kind, trivia, leadingStart, _text[start.._at], new TextSpan(start, _at));
    }

    private TokenKind Classify(char c)
    {
        if (char.IsAsciiLetter(c) || c == Syntax.Underscore)
        {
            _at = Scan(_at, ch => char.IsAsciiLetterOrDigit(ch) || ch == Syntax.Underscore);
            return TokenKind.Identifier;
        }

        if (char.IsAsciiDigit(c))
        {
            var start = _at;
            _at = ScanNumber(_at);
            var fraction = FractionLiterals.Continues(_text, start, _at);
            if (fraction)
            {
                _at = ScanNumber(_at + 1);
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

        var glyph = rules.Punctuation.FirstOrDefault(p => string.CompareOrdinal(_text, _at, p, 0, p.Length) == 0);
        if (glyph is null && !rules.SplitsUnknown)
        {
            throw sink.Refuse(source.Place(new TextSpan(_at, _at + 1)),
                $"the character `{c}` starts no token",
                "Remove it, or check for a typo. An operator symbol exists only when the stdlib's Operators.ck declares it.");
        }

        _at += glyph?.Length ?? 1;
        return TokenKind.Punctuation;
    }

    private void LexString()
    {
        var start = _at;
        _at++;
        while (_at < _text.Length && _text[_at] != Syntax.Quote && _text[_at] != Syntax.NewLine)
        {
            _at += _text[_at] == Syntax.Escape ? EscapeLength : 1;
        }

        if (_at >= _text.Length || _text[_at] != Syntax.Quote)
        {
            throw sink.Refuse(source.Place(new TextSpan(start, Math.Min(_at, _text.Length))),
                "this string literal never closes", "Close it with `\"` on the same line.");
        }

        _at++;
    }

    private void LexChar()
    {
        var start = _at;
        _at++;
        while (_at < _text.Length && _text[_at] != Syntax.Apostrophe && _text[_at] != Syntax.NewLine)
        {
            _at += _text[_at] == Syntax.Escape && _at + 1 < _text.Length && _text[_at + 1] != Syntax.NewLine ? EscapeLength : 1;
        }

        if (_at >= _text.Length || _text[_at] != Syntax.Apostrophe)
        {
            throw sink.Refuse(source.Place(new TextSpan(start, _at)),
                "this char literal never closes", "Close it with `'` on the same line.", ErrorCodes.UnterminatedChar);
        }

        _at++;
        if (CharLiterals.Refusal(_text[start.._at]) is var (message, help, code, within))
        {
            throw sink.Refuse(source.Place(new TextSpan(start + within.Start, start + within.End)), message, help, code);
        }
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
                _at = Scan(_at, ch => ch != Syntax.NewLine);
            }
            else
            {
                return;
            }
        }
    }

    /// <summary>The end of the word of a number from <paramref name="from"/>: every letter, digit and `_`, so `123abc` is one refused token.</summary>
    private int ScanNumber(int from) => Scan(from, ch => char.IsAsciiLetterOrDigit(ch) || ch == Syntax.Underscore);

    private int Scan(int from, Func<char, bool> keep)
    {
        var at = from;
        while (at < _text.Length && keep(_text[at]))
        {
            at++;
        }

        return at;
    }
}
