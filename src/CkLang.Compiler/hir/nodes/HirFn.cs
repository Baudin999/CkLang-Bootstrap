using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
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

    /// <summary>
    /// The type parameters it takes, each owned by it: its own, or its impl's, which every method of a generic impl takes
    /// as its own. The checker writes it once, so its signature and its body name the same type parameters; a tree it
    /// refused, or does not read, holds null: a method a trait declares and a Floor leaf, whose types are read where each
    /// is applied.
    /// </summary>
    public Slot<IReadOnlyList<TypeParameter>?> Generics { get; } = Slot<IReadOnlyList<TypeParameter>?>.Abandonable(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [Signature, Body];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares, Generics];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitFn(this);
}
