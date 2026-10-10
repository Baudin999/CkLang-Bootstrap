using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A function: its name, its signature, and its body, or none for a Floor leaf or a method a trait declares.</summary>
public sealed class HirFn(HirSpan span, Token name, HirSignature signature, HirBlock? body) : HirItem(span)
{
    public Token Name { get; } = name;

    public HirSignature Signature { get; } = signature;

    /// <summary>Its body; `= value` is a block of its tail alone.</summary>
    public HirBlock? Body { get; } = body;

    /// <summary>What it declares: a function of its module, an operation of its effect, a method of its trait, or a method of its impl. The resolver writes it.</summary>
    public Slot<OwnerSymbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Signature, Body];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitFn(this);
}
