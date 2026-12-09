using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A namespace: a folder of the project that is no module itself, as `Game` of `Game/Net/Bla.ck`, by its full name,
/// `Game` or `Game::Net`. No file declares it; the files in it do, and <see cref="First"/> is the `mod` line of the
/// first of them, where a name that would shadow it is told it is declared.
/// </summary>
public sealed class NamespaceSymbol(string name, HirModule first) : Symbol
{
    public string Name { get; } = name;

    /// <summary>The `mod` line of the first file in the folder or below it.</summary>
    public HirModule First { get; } = first;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitNamespace(this);
}
