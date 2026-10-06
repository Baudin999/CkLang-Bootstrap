using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`name: Type` inside a record declaration, and the comma after it when one follows.</summary>
public sealed class FieldDecl(SourceText file, Token name, Token colon, TypeRef type, Token? comma) : Node(file)
{
    public Token Name { get; } = name;

    public Token Colon { get; } = colon;

    public TypeRef Type { get; } = type;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Name, Colon, Type, Comma];
}
