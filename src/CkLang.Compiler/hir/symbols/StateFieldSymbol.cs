using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A field of the state of <see cref="Owner"/>, a mock or a <see cref="HirState"/>, which the functions of its owner
/// read and write by its bare name; a test also reads a mock's, as `StdioConsole::mock.lines`. It owns each local its
/// value holds, as a constant does.
/// </summary>
public sealed class StateFieldSymbol(HirItem owner, HirStateField field) : OwnerSymbol
{
    public HirItem Owner { get; } = owner;

    public HirStateField Field { get; } = field;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitStateField(this);
}
