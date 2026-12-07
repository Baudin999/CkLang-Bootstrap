using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// Who answers a call its written callee does not name: the provider of <see cref="Effect"/>, or the impl a trait
/// method on a value resolves to, as in `Double&lt;Int&gt;`, which has no effect. <see cref="Mock"/> is the function of
/// the provider's mock that answers the operation in a test's run, or null when the provider holds no mock.
/// </summary>
public sealed record Provided(string? Effect, string Provider, HirFn? Mock = null);
