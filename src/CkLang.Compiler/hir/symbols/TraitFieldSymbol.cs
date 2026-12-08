using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A field a trait declares, as `bar` of `trait Foo&lt;T&gt; { bar: Int }`: a value parameter of every type that
/// implements the trait, which each impl fixes, and which a part names, as `bar: b` of `Foo&lt;bar: b&gt;`. Its trait's
/// symbol makes it once.
/// </summary>
public sealed class TraitFieldSymbol(TraitSymbol owner, HirTypeParameter field) : Symbol
{
    public TraitSymbol Owner { get; } = owner;

    public HirTrait Trait => Owner.Trait;

    /// <summary>The field's declaration, its name and the type of its value.</summary>
    public HirTypeParameter Field { get; } = field;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTraitField(this);
}
