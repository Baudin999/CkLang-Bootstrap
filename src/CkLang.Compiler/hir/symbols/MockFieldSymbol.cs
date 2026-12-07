using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A field of the state of <see cref="Mock"/>, which the functions of the mock read and write by its bare name and a
/// test reads as `StdioConsole::mock.lines`. It owns each local its value holds, as a constant does.
/// </summary>
public sealed class MockFieldSymbol(HirMock mock, HirMockField field) : OwnerSymbol
{
    public HirMock Mock { get; } = mock;

    public HirMockField Field { get; } = field;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitMockField(this);
}
