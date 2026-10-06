using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`if a { b } else { false }`: the body of an operator that has no trait, written out.</summary>
public sealed class ConditionalBody(
    SourceText file,
    Token ifWord,
    Expression condition,
    Block then,
    Token elseWord,
    Block otherwise) : Node(file)
{
    public Token IfWord { get; } = ifWord;

    public Expression Condition { get; } = condition;

    public Block Then { get; } = then;

    public Token ElseWord { get; } = elseWord;

    public Block Otherwise { get; } = otherwise;

    public override IEnumerable<object?> Parts() => [IfWord, Condition, Then, ElseWord, Otherwise];
}
