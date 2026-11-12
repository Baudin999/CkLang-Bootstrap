using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One call a function makes, as the facts at its end know it: <see cref="Takes"/>, the values its destination's type
/// holds, or null when it takes no word; what is known of each argument, and each argument's term over the caller's
/// parameters, null for one it has none of. <see cref="Reached"/> says whether the facts let any path reach it: a call
/// no path reaches never runs, so it meets every requirement of its callee.
/// </summary>
public sealed record CallSite(MirCall Call, Interval? Takes, IReadOnlyList<Known> Arguments, IReadOnlyList<Term?> Terms, bool Reached);
