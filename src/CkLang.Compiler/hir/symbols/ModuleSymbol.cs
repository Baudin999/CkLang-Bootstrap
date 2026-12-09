using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A module: every file whose `mod` line names it in one folder, the stdlib's or the project's. Its name is its full
/// name, its namespace before the name its `mod` line writes, as `Game::Net::Socket`.
/// </summary>
public sealed class ModuleSymbol(string name, IReadOnlyList<HirFile> files) : Symbol
{
    public string Name { get; } = name;

    /// <summary>Its files, in the order the compile was given them; the first one's `mod` line declares it.</summary>
    public IReadOnlyList<HirFile> Files { get; } = files;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitModule(this);
}
