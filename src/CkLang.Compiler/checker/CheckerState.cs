namespace CkLang.Compiler.Checker;

/// <summary>Where the checker stands as it reads: the program it notes what it settles in, and the scopes open now.</summary>
public sealed record CheckerState(CheckedProgram Program, Scopes Scopes);
