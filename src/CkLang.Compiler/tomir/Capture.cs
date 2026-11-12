using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A local of the function a lambda is written in that the lambda reads, of its concrete type there. A parameter of
/// type `Fn` it reads is a function value of its own: <see cref="Passed"/> is the instance passed for it, and null for
/// a value.
/// </summary>
public sealed record Capture(HirNode Local, CkType Type, FunctionInstance? Passed)
{
    /// <summary>The parameter of type `Fn` the capture is, or null for a value.</summary>
    public HirLocalParameter? Fn => Passed is null ? null : (HirLocalParameter)Local;
}
