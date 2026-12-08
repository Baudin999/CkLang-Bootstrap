using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One argument inside `&lt;…&gt;`, a type, an integer size or a size computed from sizes, and the comma after it, when one follows.</summary>
public sealed class TypeArgument(SourceText file, ArgumentRef value, Token? comma) : Node(file), ISeparated
{
    public ArgumentRef Value { get; } = value;

    /// <summary>The type the argument is; null for a size.</summary>
    public TypeRef? Type => Value as TypeRef;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Value, Comma];
}
