using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A call in <paramref name="Caller"/> whose callee only <see cref="CallGraph.Reach"/> knows: `keep(n)`, which applies
/// <paramref name="Applied"/>, a parameter of type `Fn`, and reaches each function passed to it; or `t.area()`, the
/// method <paramref name="Given"/> a guard gives, which reaches the impl at each concrete receiver its caller's
/// specialisations pin.
/// </summary>
public sealed record Deferral(FnDecl Caller, Parameter? Applied = null, ResolvedCall? Given = null);
