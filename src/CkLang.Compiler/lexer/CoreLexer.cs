using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>The hand-written core lexer. It turns a source file into tokens that keep every byte as text or trivia.</summary>
public sealed class CoreLexer(SourceText source, LexerRules rules)
{
    /// <summary>A backslash and the character it escapes.</summary>
    private const int EscapeLength = 2;

    private readonly string _text = source.Text;
    private int _at;

    public static IReadOnlyList<Token> Lex(SourceText source, LexerRules rules) => new CoreLexer(source, rules).LexAll();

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
            _at = Scan(_at, ch => char.IsAsciiLetterOrDigit(ch) || ch == Syntax.Underscore);
            if (IntegerLiterals.Refusal(_text[start.._at]) is var (message, help, code))
            {
                throw new DiagnosticException(source, new TextSpan(start, _at), message, help, code);
            }

            return TokenKind.Integer;
        }

        if (c == Syntax.Quote)
        {
            LexString();
            return TokenKind.String;
        }

        var glyph = rules.Punctuation.FirstOrDefault(p => string.CompareOrdinal(_text, _at, p, 0, p.Length) == 0);
        if (glyph is null && !rules.SplitsUnknown)
        {
            throw new DiagnosticException(source, new TextSpan(_at, _at + 1),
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
            throw new DiagnosticException(source, new TextSpan(start, Math.Min(_at, _text.Length)),
                "this string literal never closes", "Close it with `\"` on the same line.");
        }

        _at++;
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
