using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One argument inside `&lt;…&gt;`: a type, or an integer size. The comma after it, when one follows.</summary>
public sealed class TypeArgument(SourceText file, TypeRef? type, Token? size, Token? comma) : Node(file), ISeparated
{
    public TypeRef? Type { get; } = type;

    public Token? Size { get; } = size;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Type, Size, Comma];
}
