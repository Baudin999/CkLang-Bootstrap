using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A type written in source: `Int`, or `List&lt;Person, 12&gt;` with its arguments.</summary>
public sealed class TypeRef(SourceText file, Token name, TypeArguments? arguments) : Node(file)
{
    public Token Name { get; } = name;

    public TypeArguments? Arguments { get; } = arguments;

    public override IEnumerable<object?> Parts() => [Name, Arguments];
}
