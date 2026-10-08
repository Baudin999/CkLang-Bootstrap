namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A condition and the branch each outcome takes: <see cref="Then"/> when it holds, <see cref="Otherwise"/>, or
/// nothing when that is absent, when it does not. An `if` is one, and so is a comprehension's filter, whose body is
/// its then branch.
/// </summary>
public sealed record Choice(Expression Condition, Block Then, Block? Otherwise)
{
    /// <summary>The type test the condition is, as `s is P` in `if s is P { … }`, which narrows each branch; else null.</summary>
    public IsExpression? Test => Condition as IsExpression;
}
