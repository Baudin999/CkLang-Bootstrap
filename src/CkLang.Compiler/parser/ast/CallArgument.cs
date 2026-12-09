using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One argument of a call, `a` or `mut a`, and the comma after it when one follows. `mut` passes the place `a` to a mut
/// parameter, which writes it where it lies.
/// </summary>
public sealed class CallArgument(SourceText file, Token? mut, Expression value, Token? comma) : Node(file), ISeparated
{
    /// <summary>The `mut` that passes the argument as a place, or null for an argument passed as its value.</summary>
    public Token? Mut { get; } = mut;

    public Expression Value { get; } = value;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Mut, Value, Comma];
}
