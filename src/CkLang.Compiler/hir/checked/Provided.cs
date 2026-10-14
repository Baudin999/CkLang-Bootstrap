namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// Who answers a call its written callee does not name: the provider of <see cref="Effect"/>, or the impl a trait
/// method on a value resolves to, as in `Double&lt;Int&gt;`, which has no effect.
/// </summary>
public sealed record Provided(string? Effect, string Provider);
