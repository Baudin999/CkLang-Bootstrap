using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`|&gt; describe` or `|&gt; (n: Int) =&gt; n * 2`: a step of a pipe, a function by its name or a lambda.</summary>
public sealed class PipeStep(SourceText file, Token pipe, Expression step) : Node(file)
{
    public Token Pipe { get; } = pipe;

    /// <summary>The function by its name or its path, or the lambda.</summary>
    public Expression Step { get; } = step;

    public override IEnumerable<object?> Parts() => [Pipe, Step];
}
