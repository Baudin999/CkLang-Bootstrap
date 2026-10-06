using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads `operator infix + { precedence: 9, trait: Add&lt;A, B, R&gt; } (a: A, b: B) -> R = trait.add(a, b)`. The
/// lexer does not know a glyph before this declaration exists, so it skims one character at a time; the glyph is
/// the run of those characters with no space between them.
/// </summary>
public sealed class OperatorReader(TokenCursor cursor)
{
    public StdlibItem Read()
    {
        cursor.Take();
        var fixity = cursor.ExpectName(Expectations.Fixity);
        var start = cursor.Current.Kind == TokenKind.Punctuation ? cursor.Take() : throw cursor.Unexpected(Expectations.Glyph);
        var glyph = start.Text;
        while (cursor.Current.Kind == TokenKind.Punctuation && cursor.Current.LeadingTrivia.Length == 0 && !cursor.Current.Is(OpenBrace))
        {
            glyph += cursor.Take().Text;
        }

        cursor.Expect(OpenBrace);
        int? precedence = null;
        Token? trait = null;
        while (!cursor.Current.Is(CloseBrace))
        {
            var key = cursor.Take();
            cursor.Expect(Colon);
            precedence = key.Is(Precedence) ? ReadPrecedence() : precedence;
            trait = key.Is(Trait) ? ReadTrait() : trait;
            Skimmer.Until(cursor, token => token.Is(Comma) || token.Is(CloseBrace));
            cursor.TakeIf(Comma);
        }

        cursor.Expect(CloseBrace);
        var declared = precedence ?? throw new DiagnosticException(cursor.File, start.Span, null,
            $"the operator `{glyph}` declares no precedence", "Declare one, as in `precedence: 9,`.");
        var method = trait is null ? null : ReadMethod();
        Skimmer.ToItemEnd(cursor);
        return new OperatorDecl(cursor.File, start, glyph, fixity.Is(Infix), declared, trait, method);
    }

    private int ReadPrecedence() =>
        cursor.Current.Kind == TokenKind.Integer
        && int.TryParse(cursor.Current.Text, NumberStyles.None, CultureInfo.InvariantCulture, out var precedence)
            ? Taken(precedence)
            : throw cursor.Unexpected(Expectations.IntegerBound);

    private Token ReadTrait()
    {
        var trait = cursor.ExpectName(Expectations.TypeName);
        Skimmer.SkipAngles(cursor);
        return trait;
    }

    /// <summary>The method of the body `= trait.method(…)`, the witness named by the `trait:` field.</summary>
    private Token ReadMethod()
    {
        Skimmer.Until(cursor, token => token.Is(EqualsSign) || Skimmer.AtItemEnd(cursor));
        cursor.Expect(EqualsSign);
        cursor.ExpectWord(Trait);
        cursor.Expect(Dot);
        return cursor.ExpectName(Expectations.FunctionName);
    }

    private int Taken(int precedence)
    {
        cursor.Take();
        return precedence;
    }
}
