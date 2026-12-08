using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A field of <see cref="State"/>, an actor's or a mock's, which the functions of its owner read and write by its bare
/// name; a test also reads a mock's, as `StdioConsole::mock.lines`. It owns each local its value holds, as a constant
/// does.
/// </summary>
public sealed class StateFieldSymbol(HirState state, HirStateField field) : OwnerSymbol
{
    public HirState State { get; } = state;

    public HirStateField Field { get; } = field;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitStateField(this);
}
