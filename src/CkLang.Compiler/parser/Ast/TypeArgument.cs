using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`&lt;Type&gt;` after a type name. This slice parses one argument.</summary>
public sealed class TypeArgument(SourceText file, Token open, TypeRef type, Token close) : Node(file)
{
    public Token Open { get; } = open;

    public TypeRef Type { get; } = type;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, Type, Close];
}
