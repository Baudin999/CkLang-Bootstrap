using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One call a function makes, as the facts at its end know it: <see cref="Takes"/>, the values its destination's type
/// holds, or null when it takes no word, and what it passes, <see cref="Passing"/>. <see cref="Reached"/> says whether
/// the facts let any path reach it: a call no path reaches never runs, so it meets every requirement of its callee.
/// </summary>
public sealed record CallSite(MirCall Call, Known? Takes, Passing Passing, bool Reached);
