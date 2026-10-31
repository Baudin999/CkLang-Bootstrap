using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One argument inside `&lt;…&gt;`: a type, an integer size, or a sum, `a + b`, whose first term is the
/// <see cref="Type"/> and each later one in <see cref="Added"/> after its `+`. The comma after it, when one follows.
/// </summary>
public sealed class TypeArgument(SourceText file, TypeRef? type, Token? size, Token? comma, IReadOnlyList<(Token Plus, TypeRef Term)>? added = null)
    : Node(file), ISeparated
{
    public TypeRef? Type { get; } = type;

    public Token? Size { get; } = size;

    public Token? Comma { get; } = comma;

    /// <summary>Each term a sum adds to its first, after its `+`; empty for an argument that is no sum.</summary>
    public IReadOnlyList<(Token Plus, TypeRef Term)> Added { get; } = added ?? [];

    public override IEnumerable<object?> Parts() => [Type, .. Added.SelectMany(term => new object?[] { term.Plus, term.Term }), Size, Comma];
}
