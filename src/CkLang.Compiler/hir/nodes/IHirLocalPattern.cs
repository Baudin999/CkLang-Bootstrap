using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A pattern that declares a local, which the arm's code reads: a <see cref="HirBindingPattern"/>, or `_`, a
/// <see cref="HirDiscardPattern"/>, whose local no code reads.
/// </summary>
public interface IHirLocalPattern
{
    public Token Name { get; }

    /// <summary>Where it is written.</summary>
    public HirSpan Span { get; }

    /// <summary>The local it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; }

    /// <summary>
    /// The declaration whose code holds it: a function, an operation, a trait's or an impl's method, an operator, or a
    /// constant whose value holds it. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; }

    /// <summary>The type of the value it binds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; }
}
