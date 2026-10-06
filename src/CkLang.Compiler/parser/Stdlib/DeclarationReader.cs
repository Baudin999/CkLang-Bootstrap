using CkLang.Compiler.Lexer;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads the type-tier declarations of a stdlib unit: a machine leaf, a non-leaf newtype's name and traits, an
/// alias, a trait's method names and a top-level `fn`'s name. A form it does not read, it steps over and answers null.
/// </summary>
public sealed class DeclarationReader(TokenCursor cursor, TypeParser types)
{
    public StdlibItem ReadFn()
    {
        cursor.Take();
        var head = new FnHead(cursor.File, cursor.ExpectName(Expectations.FunctionName));
        Skimmer.ToItemEnd(cursor);
        return head;
    }

    /// <summary>`type Name = Type`. A generic alias, or one whose target is more than a type, is stepped over.</summary>
    public StdlibItem? ReadAlias()
    {
        cursor.Take();
        var name = cursor.ExpectName(Expectations.TypeName);
        if (cursor.TakeIf(EqualsSign) is null)
        {
            Skimmer.ToItemEnd(cursor);
            return null;
        }

        var alias = new AliasDecl(cursor.File, name, types.ParseType());
        if (Skimmer.AtItemEnd(cursor))
        {
            return alias;
        }

        Skimmer.ToItemEnd(cursor);
        return null;
    }

    /// <summary>A leaf, `newtype i8 { size: 8, ... }`, or any other newtype by its name and `composes` clause.</summary>
    public StdlibItem ReadNewtype()
    {
        cursor.Take();
        var name = cursor.ExpectName(Expectations.TypeName);
        if (cursor.Current.Is(OpenBrace))
        {
            return new LeafDecl(cursor.File, name, ReadAttributes());
        }

        Skimmer.Until(cursor, token => token.Is(Composes) || Skimmer.AtItemEnd(cursor));
        var composes = new List<Token>();
        if (cursor.Current.Is(Composes))
        {
            do
            {
                cursor.Take();
                composes.Add(cursor.ExpectName(Expectations.TypeName));
                Skimmer.SkipAngles(cursor);
            }
            while (cursor.Current.Is(Comma));
        }

        Skimmer.ToItemEnd(cursor);
        return new NewtypeDecl(cursor.File, name, composes);
    }

    /// <summary>`trait Name&lt;…&gt; composes … { fn a(…) … }`, by the names of its methods.</summary>
    public StdlibItem ReadTrait()
    {
        cursor.Take();
        var name = cursor.ExpectName(Expectations.TypeName);
        Skimmer.Until(cursor, token => token.Is(OpenBrace));
        cursor.Expect(OpenBrace);
        var methods = new List<Token>();
        while (!cursor.Current.Is(CloseBrace) && cursor.Current.Kind != TokenKind.EndOfFile)
        {
            if (cursor.Current.Is(Fn))
            {
                cursor.Take();
                methods.Add(cursor.ExpectName(Expectations.FunctionName));
            }

            Skimmer.ToMemberEnd(cursor);
        }

        cursor.Expect(CloseBrace);
        Skimmer.ToItemEnd(cursor);
        return new TraitDecl(cursor.File, name, methods);
    }

    private Dictionary<string, Token> ReadAttributes()
    {
        cursor.Take();
        var attributes = new Dictionary<string, Token>(StringComparer.Ordinal);
        while (!cursor.Current.Is(CloseBrace))
        {
            var key = cursor.ExpectName(Expectations.FieldName);
            cursor.Expect(Colon);
            attributes[key.Text] = cursor.Take();
            cursor.TakeIf(Comma);
        }

        cursor.Expect(CloseBrace);
        return attributes;
    }
}
