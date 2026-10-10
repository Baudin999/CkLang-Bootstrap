using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`record Name { field: Type }`: a record a program declares, which takes no type parameters and declares one field or more.</summary>
public sealed class HirRecordDecl(HirSpan span, Token name, HirParameterList<HirFieldDecl> fields) : HirItem(span), IHirRecord
{
    public Token Name { get; } = name;

    public HirParameterList<HirFieldDecl> Fields { get; } = fields;

    HirParameterList<HirFieldDecl>? IHirRecord.Fields => Fields;

    /// <summary>The record it declares, with its fields. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Fields];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitRecordDecl(this);
}
