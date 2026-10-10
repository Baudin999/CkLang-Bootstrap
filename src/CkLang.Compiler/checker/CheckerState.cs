namespace CkLang.Compiler.Checker;

/// <summary>
/// Where the checker stands as it reads: the program it notes what it settles in, the scopes open now, and every name
/// it bound, for the agreement leg.
/// </summary>
public sealed record CheckerState(CheckedProgram Program, Scopes Scopes, BoundNames Bound);
