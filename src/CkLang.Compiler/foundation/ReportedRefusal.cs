namespace CkLang.Compiler.Foundation;

/// <summary>
/// Stops a phase where it meets what was refused already, a name the resolver refused or a declaration an earlier step
/// refused, without a diagnostic of its own: the refusal that says why is reported once, so one refusal never cascades.
/// Only the boundary catches it, as it catches a <see cref="DiagnosticException"/>.
/// </summary>
public sealed class ReportedRefusal() : Exception("a refusal reported already");
