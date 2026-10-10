using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`record Name { field: Type }`, or a variant of a data type, `| Circle { r: Int }`.</summary>
public sealed class HirRecordDecl : HirItem
{
    /// <summary>`record`, or the `|` of a variant.</summary>
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public HirParameterList? Generics { get; init; }

    /// <summary>Its fields, or null for a variant without any.</summary>
    public HirParameterList? Fields { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitRecordDecl(this);
}
