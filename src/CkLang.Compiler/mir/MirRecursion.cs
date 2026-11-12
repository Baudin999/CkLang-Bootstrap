using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The recursion a function counts the levels of. <see cref="Cycle"/> names it: the declaration of the first function,
/// in source order, of the call cycle whose counts the function holds. <see cref="Levels"/> is the N of the function's
/// own `rec&lt;N&gt;`, the most levels of it that run at once, or null for a lambda, which carries the counts of the
/// function that holds it and declares no bound of its own.
/// </summary>
public sealed record MirRecursion(SourceId Cycle, long? Levels);
