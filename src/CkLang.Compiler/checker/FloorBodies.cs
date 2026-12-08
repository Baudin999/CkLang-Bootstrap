using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one owner of a stdlib function whose body names one Floor leaf over its own parameters, which whatever reaches
/// the function reaches in place, because its body is that leaf: an operator application whose stdlib impl's method it
/// is, or a call of it, as `Assert::that(c)` calls the stdlib provider's `that`. The checker never reads such a body as
/// code.
/// </summary>
public sealed class FloorBodies(TypeResolver resolver, HirPhase phase)
{
    /// <summary>
    /// The leaf <paramref name="function"/>, a stdlib function, names over <paramref name="operands"/>, at the type its
    /// first type argument writes, answering <paramref name="result"/>, which what reaches the function reaches in
    /// place; null when its body is more than one Floor leaf over its parameters, or a leaf of every list, as `a ++ b`'s
    /// `Floor::concatenated`, which what reaches it then calls. A body that gives the leaf other than one type argument
    /// per type parameter Floor.ckh declares is refused once, where it is written, when the function's body is checked;
    /// what reaches the function is not refused for it.
    /// </summary>
    public ResolvedOperator? Leaf(HirFn function, IReadOnlyList<HirExpression> operands, CkType result)
    {
        if (Of(function, operands) is not ({ } leaf, { } given, { } arguments))
        {
            return null;
        }

        if (leaf.Symbol.Value is not FunctionSymbol)
        {
            return null;
        }

        if (FloorLeaves.Listing(leaf.Name.Text) is not null)
        {
            return null;
        }

        return new ResolvedOperator(FloorLeaves.Named(leaf.Name.Text), resolver.Resolve((HirType)given[0]), result, arguments);
    }

    /// <summary>
    /// The leaf's segment, its type arguments, the first of which is the type it works at, and its arguments with the
    /// <paramref name="operands"/> standing for the method's parameters, when the body is `Floor::leaf&lt;T&gt;(…)`, or
    /// `Floor::ishl&lt;T, N&gt;(…)` with the shift's count type, over the method's own parameters in order, with `true`
    /// or `false` among them; else null. A coercion between a newtype over a leaf type and that type changes no byte,
    /// so the body may read a parameter of a newtype as its representation, `a::&lt;i64&gt;`, and the leaf's answer as
    /// the method's result, a newtype over the type the leaf answers,
    /// `Floor::iadd&lt;i64&gt;(…)::&lt;Decimal&lt;p&gt;&gt;`: each is the operand, or the answer, in place.
    /// </summary>
    private (HirPathSegment Leaf, IReadOnlyList<HirTypeArgument> Given, IReadOnlyList<HirExpression> Arguments)? Of(HirFn method,
        IReadOnlyList<HirExpression> operands)
    {
        var within = resolver.Within(method);
        if (method.Body is not { Statements: [], Tail: { } tail } || Unwrapped(method, tail, within) is not
            {
                Callee: HirPath { Segments: [{ Name: var floor, Arguments: null }, { Arguments: [HirType, ..] given } leaf] },
            } call
            || !floor.Is(Syntax.FloorModule))
        {
            return null;
        }

        var parameters = method.Signature.Parameters.Parameters;
        var read = call.Arguments.Where(argument => argument is not HirBool).Select(argument => Read(argument, parameters, within));
        if (parameters.Count != operands.Count || !read.SequenceEqual(parameters))
        {
            return null;
        }

        var next = 0;
        return (leaf, given, [.. call.Arguments.Select(argument => argument is HirBool ? argument : operands[next++])]);
    }

    /// <summary>
    /// The call <paramref name="tail"/>, the body of <paramref name="method"/>, is: itself, or the call whose answer it
    /// coerces into the method's result, a newtype over that answer's type, the leaf's first type argument; else null.
    /// <paramref name="within"/> reads the types the body writes.
    /// </summary>
    private HirCall? Unwrapped(HirFn method, HirExpression tail, TypeResolver within)
    {
        if (tail is not HirCoercion { Value: HirCall wrapped } coercion)
        {
            return tail as HirCall;
        }

        return wrapped.Callee is HirPath { Segments: [_, { Arguments: [HirType at, ..] }] }
            && within.Resolve(coercion.Target) is DistinctType result && result == method.Signature.Result.Read(phase)
            && result.Representation == within.Resolve(at)
            ? wrapped
            : null;
    }

    /// <summary>
    /// The parameter of <paramref name="parameters"/> <paramref name="argument"/> reads: by its name, or as the
    /// representation of the newtype it is of, which <paramref name="within"/> reads as the body writes it; else null.
    /// </summary>
    private HirValueParameter? Read(HirExpression argument, IReadOnlyList<HirValueParameter> parameters, TypeResolver within)
    {
        var named = argument is HirCoercion { Value: HirName inner } ? inner : argument as HirName;
        var parameter = parameters.FirstOrDefault(candidate => candidate.Name.Text == named?.Name.Text);
        return argument is not HirCoercion coercion || parameter is null ? parameter
            : parameter.Stored.Read(phase) is DistinctType distinct && within.Resolve(coercion.Target) == distinct.Representation ? parameter
            : null;
    }
}
