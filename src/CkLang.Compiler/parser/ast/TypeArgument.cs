using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One argument inside `&lt;…&gt;`, a type, an integer size or a size computed from sizes, and the comma after it, when
/// one follows. A named one writes the part of the type it gives before a colon, as `size: n` of `String&lt;size: n&gt;`.
/// </summary>
public sealed class TypeArgument(SourceText file, Token? part, Token? colon, ArgumentRef value, Token? comma) : Node(file), ISeparated
{
    /// <summary>The name of the part it gives, `size` of `size: n`; null for an argument given by its position.</summary>
    public Token? Part { get; } = part;

    public Token? Colon { get; } = colon;

    public ArgumentRef Value { get; } = value;

    /// <summary>The type the argument is; null for a size.</summary>
    public TypeRef? Type => Value as TypeRef;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Part, Colon, Value, Comma];
}
