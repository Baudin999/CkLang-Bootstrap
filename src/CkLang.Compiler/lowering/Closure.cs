using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// A lambda bound to a parameter of type `Fn`. Its body reads the names of the function it was written in by place
/// and never writes them, through the one <see cref="NameTable"/>, where that function stays open while the lambda
/// lowers. Its key is the lambda, the function lowered when it was written, and the instance of the function it was
/// written in, which fix every place and every substituted value it reads.
/// </summary>
public sealed record Closure(LambdaExpression Lambda, string Key) : FnBinding(Key)
{
    /// <summary><paramref name="lambda"/>, written in the lowering of <paramref name="symbol"/>, in <paramref name="instance"/>.</summary>
    public static Closure Written(LambdaExpression lambda, string symbol, string instance)
    {
        var (line, column) = lambda.File.Position(lambda.Span.Start);
        return new(lambda, $"{lambda.File.Path}:{line}:{column}@{symbol}:{instance}");
    }
}
