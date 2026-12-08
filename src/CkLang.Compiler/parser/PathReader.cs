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
    /// <summary>Whether `::mock` follows here, which opens the read of a module's mock, as in `StdioConsole::mock.lines`.</summary>
    public bool AtMock => cursor.Current.Is(PathSeparator) && cursor.Peek(1).Is(Mock);

    /// <summary>Whether the coercion `::&lt;T&gt;` opens at the current token.</summary>
    public bool AtCoercion => cursor.Current.Is(CoercionOpen);

    /// <summary>
    /// The names of a path, `a::b`, each with the type arguments <paramref name="arguments"/> reads after it; the first
    /// is read as <paramref name="first"/>.
    /// </summary>
    public List<PathSegment> Segments(string first, Func<TypeArguments?> arguments) =>
        Path(separator => Segment(separator, first, arguments));

    /// <summary>The names of an effect, `Log` or `console::Terminal`, each as <paramref name="name"/> reads.</summary>
    public List<EffectSegment> Effect(Func<Token> name) =>
        Path(separator => new EffectSegment(cursor.File, separator, name()));

    /// <summary>
    /// The segments of a path: the first, then one after each `::`, each as <paramref name="segment"/> builds it. A
    /// `::` before `mock` ends the path: `StdioConsole::mock.lines` reads a mock's state, which <see cref="AtMock"/> finds.
    /// </summary>
    private List<T> Path<T>(Func<Token?, T> segment)
    {
        var segments = new List<T> { segment(null) };
        while (cursor.Current.Is(PathSeparator) && !AtMock)
        {
            segments.Add(segment(cursor.Take()));
        }

        return segments;
    }

    private PathSegment Segment(Token? separator, string first, Func<TypeArguments?> arguments)
    {
        var expected = separator is null ? first : Expectations.PathName;
        var name = cursor.ExpectName(expected);
        return new PathSegment(cursor.File, separator, name, arguments());
    }

    /// <summary>The `::` and the type name that follow a module in a type written through it, `Todo::Task`.</summary>
    public (Token Separator, Token Name)? QualifiedTypeName()
    {
        if (cursor.TakeIf(PathSeparator) is not { } separator)
        {
            return null;
        }

        return (separator, cursor.ExpectName(Expectations.TypeName));
    }

    /// <summary>
    /// The trait and the `::` that a part written through its trait starts with, `Foo::` of `Foo::x: n`, taken when a
    /// name and a `:` follow them; null, taking nothing, when none starts here.
    /// </summary>
    public (Token Trait, Token Separator)? PartTrait()
    {
        if (!TokenCursor.IsName(cursor.Current) || !cursor.Peek(1).Is(PathSeparator))
        {
            return null;
        }

        if (!TokenCursor.IsName(cursor.Peek(2)) || !cursor.Peek(3).Is(Colon))
        {
            return null;
        }

        return (cursor.Take(), cursor.Take());
    }

    /// <summary>
    /// The place of the part's name <paramref name="at"/> tokens ahead, past the trait a part written through it starts
    /// with, `Foo::` of `Foo::x: n`: <paramref name="at"/> itself when none does. It only peeks.
    /// </summary>
    public int PartStart(int at)
    {
        if (!TokenCursor.IsName(cursor.PeekClosing(at)) || !cursor.PeekClosing(at + 1).Is(PathSeparator))
        {
            return at;
        }

        if (!TokenCursor.IsName(cursor.PeekClosing(at + 2)) || !cursor.PeekClosing(at + 3).Is(Colon))
        {
            return at;
        }

        return at + 2;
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
