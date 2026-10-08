using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A name after the first in a pattern on traits, with the word that joins it, as `and Sides` in `Area and Sides`.</summary>
public sealed class JoinedName(SourceText file, Token joiner, Token name) : Node(file)
{
    public Token Joiner { get; } = joiner;

    public Token Name { get; } = name;

    public override IEnumerable<object?> Parts() => [Joiner, Name];
}
