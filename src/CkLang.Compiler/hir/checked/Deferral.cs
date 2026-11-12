using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A call in <paramref name="Caller"/> whose callee only <see cref="CallGraph.Reach"/> knows: `keep(n)`, which applies
/// <paramref name="Applied"/>, a parameter of type `Fn` of a function or a lambda, and reaches each function passed to
/// it; or `t.area()`, the method <paramref name="Given"/> a guard gives, which reaches the impl at each concrete
/// receiver its caller's specialisations pin.
/// </summary>
public sealed record Deferral(HirFn Caller, IReadOnlyList<TypeTest> Under, HirLocalParameter? Applied = null, ResolvedCall? Given = null);
