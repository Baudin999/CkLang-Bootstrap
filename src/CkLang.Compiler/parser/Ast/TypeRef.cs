using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A type written in source: `Int`, or `List&lt;String&gt;` with one type argument.</summary>
public sealed class TypeRef(SourceText file, Token name, TypeArgument? argument) : Node(file)
{
    public Token Name { get; } = name;

    public TypeArgument? Argument { get; } = argument;

    public override IEnumerable<object?> Parts() => [Name, Argument];
}
