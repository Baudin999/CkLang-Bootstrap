using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A name the scope binds nothing that is a word glued to an integer body, `EUR23`, left open with its reading as a
/// marked literal, <see cref="Literal"/>: the word its prefix, the digits its body. Claims are known once every file is
/// read, so the checker closes it: that literal where a claim owns the word, and a name bound nowhere where none does.
/// </summary>
public sealed class OpenLiteralSymbol(HirMarked literal) : Symbol
{
    public HirMarked Literal { get; } = literal;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenLiteral(this);
}
