namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// What a name refers to, as the resolver writes it into the node that bears the name. A symbol settled by the scope
/// points at the HIR node that declares it. A name only types can settle holds an open symbol, which lists what it may
/// be and is never a guess; the checker closes it. A refused name holds the diagnostic that refused it. The hierarchy is
/// closed: every symbol is one of the kinds <see cref="ISymbolVisitor{T}"/> lists.
/// </summary>
public abstract class Symbol
{
    private protected Symbol()
    {
    }

    public abstract T Accept<T>(ISymbolVisitor<T> visitor);
}
