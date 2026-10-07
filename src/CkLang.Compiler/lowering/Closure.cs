using System.Collections.Immutable;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// A lambda bound to a parameter of type `Fn`, and the scope it was written in, which its body reads by place and
/// never writes: the <see cref="Locals"/> there, the <see cref="Reads"/> of the substituted parameters there, and the
/// <see cref="Lambdas"/> bound there. <see cref="Key"/> names it in a specialization's key: the lambda, and the
/// function and instance it was written in, which fix every place it reads.
/// </summary>
public sealed record Closure(LambdaExpression Lambda, IReadOnlyDictionary<Node, LoweredValue> Locals,
    ImmutableDictionary<Node, ParameterRead> Reads, IReadOnlyDictionary<Node, Closure> Lambdas, string Key)
{
    /// <summary>
    /// <paramref name="lambda"/>, written where <paramref name="locals"/>, <paramref name="reads"/> and
    /// <paramref name="lambdas"/> are bound, inside the body of <paramref name="outer"/> when one lowers: it sees
    /// what both see.
    /// </summary>
    public static Closure Capture(LambdaExpression lambda, IReadOnlyDictionary<Node, LoweredValue> locals,
        ImmutableDictionary<Node, ParameterRead> reads, IReadOnlyDictionary<Node, Closure> lambdas, Closure? outer, string key) =>
        new(lambda, Visible(outer?.Locals, locals), reads, Visible(outer?.Lambdas, lambdas), key);

    /// <summary>What <paramref name="inner"/> binds, over what <paramref name="outer"/> binds.</summary>
    private static Dictionary<Node, T> Visible<T>(IReadOnlyDictionary<Node, T>? outer, IReadOnlyDictionary<Node, T> inner)
    {
        var visible = new Dictionary<Node, T>(outer ?? new Dictionary<Node, T>(), ReferenceEqualityComparer.Instance);
        foreach (var (node, value) in inner)
        {
            visible[node] = value;
        }

        return visible;
    }
}
