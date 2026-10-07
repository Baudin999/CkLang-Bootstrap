using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One name of a path, the `::` before it unless it is the first, and the type arguments it carries.</summary>
public sealed class PathSegment(SourceText file, Token? separator, Token name, TypeArguments? arguments) : Node(file)
{
    public Token? Separator { get; } = separator;

    public Token Name { get; } = name;

    public TypeArguments? Arguments { get; } = arguments;

    public override IEnumerable<object?> Parts() => [Separator, Name, Arguments];

    /// <summary>The one name of <paramref name="path"/> when it is a lone name without type arguments, else null.</summary>
    public static Token? Bare(IReadOnlyList<PathSegment> path) => path is [{ Arguments: null } bare] ? bare.Name : null;
}
