using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`data Shape { | Circle { r: Int } | Square }`, a union over records.</summary>
public sealed class HirData : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public HirParameterList? Generics { get; init; }

    public required IReadOnlyList<HirRecordDecl> Variants { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitData(this);
}
