namespace CkLang.CLI;

/// <summary>
/// What one test given to `ckc test` came to: the warnings its compile gave, rendered as `ckc check` prints them, one
/// per line, empty when it gave none, and each of its tests.
/// </summary>
public sealed record TestsRun(string Warnings, IReadOnlyList<TestResult> Tests);
