using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A call in <paramref name="Caller"/> whose callee only <see cref="CallGraph.Reach"/> knows: `keep(n)`, which applies
/// <paramref name="Applied"/>, a parameter of type `Fn` of a function or a lambda, and reaches each function passed to
/// it; or `t.area()`, the method <paramref name="Given"/> a guard gives, which reaches the impl at each concrete
/// receiver its caller's specialisations pin; or a stdlib call of an operation, <paramref name="Wired"/>, checked against
/// the effect's declaration of it, which reaches the provider each program's config chooses, or its mock in a test's run.
/// </summary>
public sealed record Deferral(HirFn Caller, IReadOnlyList<TypeTest> Under, HirLocalParameter? Applied = null, ResolvedCall? Given = null,
    ResolvedCall? Wired = null);
