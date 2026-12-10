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

    /// <summary>
    /// A type written through the names before it, from <paramref name="first"/>, the name read already: each name with
    /// the `::` after it, as `Todo` of `Todo::Task` or `Game`, `Net` and `Socket` of `Game::Net::Socket::Conn`, and the
    /// type's own name last. No name is written before it when no `::` follows <paramref name="first"/>.
    /// </summary>
    public (IReadOnlyList<(Token Name, Token Separator)> Through, Token Name) QualifiedTypeName(Token first)
    {
        var through = new List<(Token Name, Token Separator)>();
        var name = first;
        while (cursor.TakeIf(PathSeparator) is { } separator)
        {
            through.Add((name, separator));
            name = cursor.ExpectName(Expectations.TypeName);
        }

        return (through, name);
    }

    /// <summary>
    /// The effect and the `::` before a function's name, `File::` of `fn File::remove`, taken when a `::` follows the
    /// name here; null, taking nothing, when the function's name stands alone.
    /// </summary>
    public (Token Effect, Token Separator)? AnsweredEffect()
    {
        if (!cursor.Peek(1).Is(PathSeparator))
        {
            return null;
        }

        return (cursor.ExpectName(Expectations.EffectName), cursor.Take());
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
    /// The place of the name of the type argument <paramref name="at"/> tokens ahead, which modules may qualify as
    /// `Todo::Task` or `Game::Net::Socket::Conn`: <paramref name="at"/> itself, or two tokens on for each `::` and name
    /// that follow. It only peeks.
    /// </summary>
    public int NameEnd(int at)
    {
        while (cursor.PeekClosing(at + 1).Is(PathSeparator) && TokenCursor.IsName(cursor.PeekClosing(at + 2)))
        {
            at += 2;
        }

        return at;
    }
}
