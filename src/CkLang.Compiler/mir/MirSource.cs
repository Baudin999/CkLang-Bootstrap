namespace CkLang.Compiler.Mir;

/// <summary>
/// Where the source writes what a check claims or a test tests, its 1-based line and column, and its text there on one
/// line: what `ckc flow` names a claim and a fact by.
/// </summary>
public sealed record MirSource(int Line, int Column, string Text);
