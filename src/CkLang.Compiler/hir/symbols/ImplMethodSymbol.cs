using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A method an impl writes, which answers the trait's method of its name at the impl's types. No name reaches it by its
/// scope: the checker closes a method on a value or a trait call to it by types.
/// </summary>
public sealed class ImplMethodSymbol(HirImpl impl, HirFn method) : OwnerSymbol
{
    public HirImpl Impl { get; } = impl;

    public HirFn Method { get; } = method;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitImplMethod(this);
}
