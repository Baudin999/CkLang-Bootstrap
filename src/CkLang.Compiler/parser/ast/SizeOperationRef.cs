using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`64 - n` or `w * h`: two sizes joined by `+`, `-` or `*`, grouped by the operator table's precedence.</summary>
public sealed class SizeOperationRef(SourceText file, ArgumentRef left, Token @operator, ArgumentRef right) : ArgumentRef(file)
{
    public ArgumentRef Left { get; } = left;

    public Token Operator { get; } = @operator;

    public ArgumentRef Right { get; } = right;

    public override IEnumerable<object?> Parts() => [Left, Operator, Right];
}
