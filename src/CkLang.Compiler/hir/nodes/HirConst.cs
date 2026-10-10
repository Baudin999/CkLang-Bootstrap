using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`const name: Type = value;`</summary>
public sealed class HirConst : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public required HirType Type { get; init; }

    public required HirExpression Value { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitConst(this);
}
