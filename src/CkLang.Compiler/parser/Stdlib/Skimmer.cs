using CkLang.Compiler.Lexer;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Steps over what the stdlib reader does not read. It counts brackets, so a stop word inside a body never ends
/// the step early, and it never steps past the end of the file.
/// </summary>
public static class Skimmer
{
    /// <summary>Takes tokens until, outside every bracket, the current token is one <paramref name="stop"/> accepts.</summary>
    public static void Until(TokenCursor cursor, Func<Token, bool> stop)
    {
        var depth = 0;
        while (cursor.Current.Kind != TokenKind.EndOfFile && (depth > 0 || !stop(cursor.Current)))
        {
            depth += Depth(cursor.Take());
        }
    }

    /// <summary>Steps to the word that opens the next item, or the end of the file.</summary>
    public static void ToItemEnd(TokenCursor cursor) => Until(cursor, IsItemWord);

    /// <summary>Steps over the current item, its opening word included.</summary>
    public static void SkipItem(TokenCursor cursor)
    {
        cursor.Take();
        ToItemEnd(cursor);
    }

    /// <summary>Steps to the next member of a trait or impl body, or to the brace that closes the body.</summary>
    public static void ToMemberEnd(TokenCursor cursor) => Until(cursor, token => token.Is(Fn) || token.Is(CloseBrace));

    /// <summary>Steps over a `&lt;…&gt;` argument list when one follows.</summary>
    public static void SkipAngles(TokenCursor cursor)
    {
        if (!cursor.Current.Is(Less))
        {
            return;
        }

        var depth = 0;
        do
        {
            depth += cursor.Current.Is(Less) ? 1 : cursor.Current.Is(Greater) ? -1 : 0;
            cursor.Take();
        }
        while (depth > 0 && cursor.Current.Kind != TokenKind.EndOfFile);
    }

    public static bool AtItemEnd(TokenCursor cursor) => cursor.Current.Kind == TokenKind.EndOfFile || IsItemWord(cursor.Current);

    private static bool IsItemWord(Token token) => token.Kind == TokenKind.Identifier && ItemWords.Contains(token.Text);

    private static int Depth(Token token)
    {
        if (token.Kind != TokenKind.Punctuation)
        {
            return 0;
        }

        return token.Is(OpenParen) || token.Is(OpenBracket) || token.Is(OpenBrace) ? 1
            : token.Is(CloseParen) || token.Is(CloseBracket) || token.Is(CloseBrace) ? -1 : 0;
    }
}
