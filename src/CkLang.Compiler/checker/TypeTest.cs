using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A test of a type parameter's type around a scope, an arm's or an `is` test's <paramref name="Pattern"/> on
/// <paramref name="Subject"/>, which only a specialisation decides: the scope runs in a specialisation where the pattern
/// <see cref="CheckedProgram.Holds"/> as <paramref name="Holds"/> says. An arm runs where its pattern holds and no
/// pattern before it does.
/// </summary>
public sealed record TypeTest(MatchPattern Pattern, Expression Subject, bool Holds);
