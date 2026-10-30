using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A local of the function a lambda is written in that the lambda reads, of its concrete type there. A parameter of type
/// `Fn` is passed no pointer: what arrived with the instance passed for it travels on in its place.
/// </summary>
public sealed record Capture(HirNode Local, CkType Type)
{
    /// <summary>The parameter of type `Fn` the capture is, or null for a value.</summary>
    public HirValueParameter? Fn => Type is FnType ? (HirValueParameter)Local : null;
}
