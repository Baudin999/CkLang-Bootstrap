using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Where a jump goes: a block of its function, or the stub of a raise that nothing traps, <see cref="IrRaiseStub"/>.
/// The lowering into LIR sends every jump to a block; jump threading sends a jump to a block that only raises straight
/// on to its stub. The two cases are closed.
/// </summary>
public abstract record IrDestination
{
    private IrDestination()
    {
    }

    /// <summary>The block <see cref="Label"/> names.</summary>
    public sealed record Block(IrLabel Label) : IrDestination;

    /// <summary>The stub of the raise of <see cref="Kind"/>.</summary>
    public sealed record Raise(RaiseKind Kind) : IrDestination;
}
