namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A condition and the branch each outcome takes: <see cref="Then"/> when it holds, <see cref="Otherwise"/>, or
/// nothing when that is absent, when it does not. An `if` is one, and so is a comprehension's filter, whose body is
/// its then branch, and an application of an operator whose body is written out, as `a &amp;&amp; b`.
/// </summary>
public sealed record Choice(Expression Condition, Block Then, Block? Otherwise);
