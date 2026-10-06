using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A name a `for` clause binds for each iteration: the element, or its index. It is read only.</summary>
public sealed class LoopVariable(SourceText file, Token name) : Node(file)
{
    public Token Name { get; } = name;

    public override IEnumerable<object?> Parts() => [Name];
}
