using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A call in <paramref name="Caller"/> whose callee only <see cref="CallGraph.Reach"/> knows: `keep(n)`, which applies
/// <paramref name="Applied"/>, a parameter of type `Fn`, and reaches each function passed to it; or `t.area()`, the
/// method <paramref name="Given"/> a guard gives, which reaches the impl at each concrete receiver its caller's
/// specialisations pin, in each specialisation the tests <see cref="Under"/> it let it run in.
/// </summary>
public sealed record Deferral(FnDecl Caller, Parameter? Applied = null, ResolvedCall? Given = null)
{
    /// <summary>The tests of a type parameter around the call, which decide the specialisations of its caller it runs in.</summary>
    public IReadOnlyList<TypeTest> Under { get; init; } = [];
}
