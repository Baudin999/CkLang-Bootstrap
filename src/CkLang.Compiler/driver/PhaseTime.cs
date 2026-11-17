namespace CkLang.Compiler.Driver;

/// <summary>How long one named phase of a compile took.</summary>
public sealed record PhaseTime(string Phase, TimeSpan Elapsed);
