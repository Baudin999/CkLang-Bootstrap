using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one reader of `::`. A path is a path whether it names a value, an effect or a type: `a::b`, `console::Terminal`
/// and `Todo::Task` are read here, and so is the coercion `::&lt;`, which is its own token and never a path's `::`. The
/// readers of expressions and of types ask it, and none reads `::` itself.
/// </summary>
public sealed class PathReader(TokenCursor cursor)
{
    /// <summary>Whether the coercion `::&lt;T&gt;` opens at the current token.</summary>
    public bool AtCoercion => cursor.Current.Is(CoercionOpen);

    /// <summary>
    /// The names of a path, `a::b`, each with the type arguments <paramref name="arguments"/> reads after it; the first
    /// is read as <paramref name="first"/>.
    /// </summary>
    public List<PathSegment> Segments(string first, Func<TypeArguments?> arguments)
    {
        var segments = new List<PathSegment> { new(cursor.File, null, cursor.ExpectName(first), arguments()) };
        while (cursor.Current.Is(PathSeparator))
        {
            segments.Add(new(cursor.File, cursor.Take(), cursor.ExpectName(Expectations.PathName), arguments()));
        }

        return segments;
    }

    /// <summary>The names of an effect, `Log` or `console::Terminal`, each as <paramref name="name"/> reads it.</summary>
    public List<EffectSegment> Effect(Func<Token> name)
    {
        var segments = new List<EffectSegment> { new(cursor.File, null, name()) };
        while (cursor.Current.Is(PathSeparator))
        {
            segments.Add(new(cursor.File, cursor.Take(), name()));
        }

        return segments;
    }

    /// <summary>The `::` and the type name that follow a module in a type written through it, `Todo::Task`, or null.</summary>
    public (Token Separator, Token Name)? QualifiedTypeName()
    {
        if (cursor.TakeIf(PathSeparator) is not { } separator)
        {
            return null;
        }

        return (separator, cursor.ExpectName(Expectations.TypeName));
    }

    /// <summary>
    /// Whether <paramref name="next"/>, the token after a path's type arguments, goes on with the path: a `::` or a
    /// coercion.
    /// </summary>
    public static bool Continues(Token next) => next.Is(PathSeparator) || next.Is(CoercionOpen);

    /// <summary>
    /// The place of the name of the type argument <paramref name="at"/> tokens ahead, which a module may qualify as
    /// `Todo::Task`: <paramref name="at"/> itself, or two tokens on when a `::` and a name follow. It only peeks.
    /// </summary>
    public int NameEnd(int at)
    {
        if (cursor.PeekClosing(at + 1).Is(PathSeparator) && TokenCursor.IsName(cursor.PeekClosing(at + 2)))
        {
            return at + 2;
        }

        return at;
    }
}
