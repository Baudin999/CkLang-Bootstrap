using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A function's body: a block, or `=` and the one expression that is its value.</summary>
public sealed class FnBody(SourceText file, Block? block, Token? equalsSign, Expression? value) : Node(file)
{
    public Block? Block { get; } = block;

    public Token? EqualsSign { get; } = equalsSign;

    public Expression? Value { get; } = value;

    public IReadOnlyList<Statement> Statements => Block?.Statements ?? [];

    /// <summary>The expression the function answers, or null when the block ends without one.</summary>
    public Expression? Tail => Value ?? Block?.Tail;

    public override IEnumerable<object?> Parts() => [Block, EqualsSign, Value];
}
