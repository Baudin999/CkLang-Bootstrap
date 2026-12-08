using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One argument inside `&lt;…&gt;`: a type, an integer size, or a size computed from numbers, `n + m`, `w * h` or
/// `64 - n`, whose first number is the <see cref="Type"/> or the <see cref="Size"/> and each later one in
/// <see cref="Applied"/> after its operator. The comma after it, when one follows.
/// </summary>
public sealed class TypeArgument(SourceText file, TypeRef? type, Token? size, Token? comma, IReadOnlyList<(Token Operator, TypeArgument Operand)>? applied = null)
    : Node(file), ISeparated
{
    public TypeRef? Type { get; } = type;

    public Token? Size { get; } = size;

    public Token? Comma { get; } = comma;

    /// <summary>Each number applied to the ones before it, after its operator, as written; empty for an argument that computes nothing.</summary>
    public IReadOnlyList<(Token Operator, TypeArgument Operand)> Applied { get; } = applied ?? [];

    public override IEnumerable<object?> Parts() => [Type, Size, .. Applied.SelectMany(each => new object?[] { each.Operator, each.Operand }), Comma];
}
