using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A function: its header, and its body, or none for a Floor leaf or a method a trait declares.</summary>
public sealed class HirFn : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public HirParameterList? Generics { get; init; }

    public required HirParameterList Parameters { get; init; }

    public HirWhere? Where { get; init; }

    public HirEffectRow? Row { get; init; }

    public required HirType Returns { get; init; }

    /// <summary>Its body; `= value` is a block of its tail alone.</summary>
    public HirBlock? Body { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitFn(this);
}
