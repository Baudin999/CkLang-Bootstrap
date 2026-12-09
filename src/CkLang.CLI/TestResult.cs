namespace CkLang.CLI;

/// <summary>One test `ckc test` ran: its name, and why it failed, one entry per failure, empty when it passed.</summary>
public sealed record TestResult(string Name, IReadOnlyList<string> Failures);
