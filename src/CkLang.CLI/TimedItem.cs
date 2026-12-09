using CkLang.Compiler.Driver;

namespace CkLang.CLI;

/// <summary>
/// One item a verb that runs many timed: what it is called, how long it took from start to end, and each phase its
/// clock recorded, none when the clock records none.
/// </summary>
public sealed record TimedItem(string Name, TimeSpan Took, IReadOnlyList<PhaseTime> Phases);
