namespace CkLang.Compiler.Checker;

/// <summary>A call to an operation of <paramref name="Effect"/>, which the module <paramref name="Provider"/> answers.</summary>
public sealed record Provided(string Effect, string Provider);
