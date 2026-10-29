namespace CkLang.Compiler.Foundation;

/// <summary>
/// Stops a phase where it meets what it cannot go on from: a refusal it reported into the <see cref="ErrorSink"/> just
/// now, a name the resolver refused, or a declaration an earlier step refused. It carries no diagnostic: the one that
/// says why is in the sink already, reported once, so one refusal never cascades. Only the driver catches it, at the
/// edge of the phase or of the checker's step, and goes on from what the sink holds.
/// </summary>
public sealed class ReportedRefusal() : Exception("a refusal reported already");
