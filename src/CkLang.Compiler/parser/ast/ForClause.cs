using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `for n in l` or `for (n, i) in l`, the head a `for` loop and a list comprehension share. The iterable is a sized
/// list, whose capacity bounds the iterations, or a known integer N, which runs from 0 to N - 1.
/// </summary>
public sealed class ForClause(
    SourceText file,
    Token forWord,
    Token? open,
    LoopVariable value,
    Token? comma,
    LoopVariable? index,
    Token? close,
    Token inWord,
    Expression iterable) : Node(file)
{
    public Token ForWord { get; } = forWord;

    public Token? Open { get; } = open;

    public LoopVariable Value { get; } = value;

    public Token? Comma { get; } = comma;

    /// <summary>The element's index, bound by `for (n, i) in l`; else null.</summary>
    public LoopVariable? Index { get; } = index;

    public Token? Close { get; } = close;

    public Token InWord { get; } = inWord;

    public Expression Iterable { get; } = iterable;

    public override IEnumerable<object?> Parts() => [ForWord, Open, Value, Comma, Index, Close, InWord, Iterable];
}
