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
    /// The leaf <paramref name="function"/>, a stdlib function, names over <paramref name="operands"/>, at the type of
    /// its first value, answering <paramref name="result"/>, which what reaches the function reaches in place; null
    /// when its body is more than one Floor leaf over its parameters, a leaf of every list, as `a ++ b`'s
    /// `Floor::concatenated`, or a leaf of the kernel, which what reaches it then calls.
    /// </summary>
    public ResolvedOperator? Leaf(HirFn function, IReadOnlyList<HirExpression> operands, CkType result)
    {
        if (Of(function, operands) is not ({ } leaf, { } at, { } arguments))
        {
            return null;
        }

        if (leaf.Symbol.Value is not FunctionSymbol)
        {
            return null;
        }

        if (FloorLeaves.Listing(leaf.Name.Text) is not null || FloorCalls.Syscall(leaf) is not null)
        {
            return null;
        }

        return new ResolvedOperator(FloorLeaves.Named(leaf.Name.Text), at, result, arguments);
    }

    /// <summary>
    /// The leaf's segment, the type it works at, as <see cref="At"/> reads it, and its arguments with the
    /// <paramref name="operands"/> standing for the method's parameters, when the body is `Floor::leaf(…)` over the
    /// method's own parameters in order, with `true` or `false` among them; else null. A coercion between a newtype
    /// over a leaf type and that type changes no byte, so the body may read a parameter of a newtype as its
    /// representation, `a::&lt;i64&gt;`, and the leaf's answer as the method's result, a newtype over the type the leaf
    /// works at, `Floor::iadd(a::&lt;i64&gt;, b::&lt;i64&gt;)::&lt;Decimal&lt;places: p&gt;&gt;`: each is the operand,
    /// or the answer, in place.
    /// </summary>
    private (HirPathSegment Leaf, CkType? At, IReadOnlyList<HirExpression> Arguments)? Of(HirFn method, IReadOnlyList<HirExpression> operands)
    {
        var within = resolver.Within(method);
        var parameters = method.Signature.Parameters.Parameters;
        if (method.Body is not { Statements: [], Tail: { } tail })
        {
            return null;
        }

        var call = Unwrapped(method, tail, parameters, within);
        if (call is not { Callee: HirPath { Segments: [{ Name: var floor, Arguments: null }, { Arguments: null } leaf] } })
        {
            return null;
        }

        if (!floor.Is(Syntax.FloorModule))
        {
            return null;
        }

        var read = call.Arguments.Where(argument => argument is not HirBool).Select(argument => Read(argument, parameters, within));
        if (parameters.Count != operands.Count || !read.SequenceEqual(parameters))
        {
            return null;
        }

        var next = 0;
        return (leaf, At(call, parameters, within), [.. call.Arguments.Select(argument => argument is HirBool ? argument : operands[next++])]);
    }

    /// <summary>
    /// The call <paramref name="tail"/>, the body of <paramref name="method"/>, is: itself, or the call whose answer it
    /// coerces into the method's result, a newtype over the type the leaf works at; else null.
    /// <paramref name="within"/> reads the types the body writes.
    /// </summary>
    private HirCall? Unwrapped(HirFn method, HirExpression tail, IReadOnlyList<HirValueParameter> parameters, TypeResolver within)
    {
        if (tail is not HirCoercion { Value: HirCall wrapped } coercion)
        {
            return tail as HirCall;
        }

        if (within.Resolve(coercion.Target) is not DistinctType result || result != method.Signature.Result.Read(phase))
        {
            return null;
        }

        if (result.Representation != At(wrapped, parameters, within))
        {
            return null;
        }

        return wrapped;
    }

    /// <summary>
    /// The type the leaf <paramref name="call"/> calls works at: the type of its first value as the body writes it, the
    /// type a coercion writes, as `i64` of `a::&lt;i64&gt;`, or the type of the parameter of
    /// <paramref name="parameters"/> it names; null for any other value.
    /// </summary>
    private CkType? At(HirCall call, IReadOnlyList<HirValueParameter> parameters, TypeResolver within)
    {
        var first = call.Arguments.FirstOrDefault();
        if (first is HirCoercion coercion)
        {
            return within.Resolve(coercion.Target);
        }

        if (first is not HirName named)
        {
            return null;
        }

        var parameter = parameters.FirstOrDefault(candidate => candidate.Name.Text == named.Name.Text);
        return parameter?.Stored.Read(phase);
    }

    /// <summary>
    /// The parameter of <paramref name="parameters"/> <paramref name="argument"/> reads: by its name, or as the
    /// representation of the newtype it is of, which <paramref name="within"/> reads as the body writes it; else null.
    /// </summary>
    private HirValueParameter? Read(HirExpression argument, IReadOnlyList<HirValueParameter> parameters, TypeResolver within)
    {
        var named = argument is HirCoercion { Value: HirName inner } ? inner : argument as HirName;
        var parameter = parameters.FirstOrDefault(candidate => candidate.Name.Text == named?.Name.Text);
        if (argument is not HirCoercion coercion || parameter is null)
        {
            return parameter;
        }

        if (parameter.Stored.Read(phase) is DistinctType distinct && within.Resolve(coercion.Target) == distinct.Representation)
        {
            return parameter;
        }

        return null;
    }
}
