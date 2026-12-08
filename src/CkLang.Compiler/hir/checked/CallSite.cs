using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// One call the checker read. An operation's call records its provider's function as the callee, and a trait method's
/// call its impl's method, so flow and lowering see neither effects nor traits; a method a guard gives a type
/// parameter is a site of each impl method its specialisations reach. A `::&lt;T&gt;` that calls a type's `widen` is a
/// site of each instance of it the conversion calls, and holds no argument: it passes the value, or a part of it, which
/// no expression of its own writes. <see cref="Arguments"/> holds the value
/// of each of the callee's parameters, in order. A call to a parameter of type `Fn`, `keep(n)`, is a site of each
/// function passed to it, and names that parameter in <see cref="Applied"/>. A call to a generic function holds, in
/// <see cref="Types"/>, the type the call pins each type parameter to, written in the caller's terms: a type parameter
/// of the caller stays one.
/// </summary>
public sealed record CallSite(HirFn Caller, HirExpression Call, HirFn Callee, Provided? Through, IReadOnlyList<HirExpression> Arguments,
    IReadOnlyList<TypeTest> Under, HirLocalParameter? Applied = null)
{
    public IReadOnlyList<CkType> Types { get; init; } = [];
}
