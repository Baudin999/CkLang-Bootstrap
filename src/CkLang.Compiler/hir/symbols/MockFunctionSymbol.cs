using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A function a mock writes, which answers the operation of its name in a test's run, in place of its module's own. No
/// name reaches it by its scope: a test's run reaches it through the operation.
/// </summary>
public sealed class MockFunctionSymbol(HirMock mock, HirFn function) : OwnerSymbol
{
    public HirMock Mock { get; } = mock;

    public HirFn Function { get; } = function;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitMockFunction(this);
}
