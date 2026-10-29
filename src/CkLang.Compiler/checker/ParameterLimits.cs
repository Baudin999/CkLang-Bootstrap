using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The calling convention passes each word of a call in a register of its own, <see cref="CallingLimits.MostParameters"/>
/// of them: the address a result stored in bytes is written at, each parameter but one of type `Fn`, then each capture
/// of the lambda passed for each parameter of type `Fn`, or of the lambda the instance is, then the level a function
/// that stacks its own frames runs at. An instance that takes more is refused at the parameter past the limit, at the lambda whose
/// captures push it past, or at the `rec&lt;N&gt;` whose level does.
/// </summary>
public static class ParameterLimits
{
    private const int Most = CallingLimits.MostParameters;

    /// <summary>Refuses <paramref name="instance"/> when its call takes more words than the registers hold.</summary>
    public static void Require(FunctionInstance instance, CheckedProgram program, ErrorSink sink)
    {
        var words = (instance.Lambda?.Parameters ?? (IReadOnlyList<HirParameter>)instance.Function.Signature.Parameters.Parameters)
            .Where(parameter => Passing.Word(program.StoredOf(parameter))).ToList();
        var result = Substitution.Of(instance.Lambda is { } written ? ((FnType)program.TypeOf(written)).Result : program.Read(instance.Function.Signature.Result),
            instance.Function, instance.Types);
        var pointer = result.Scalar ? 0 : 1;
        var taken = pointer + words.Count;
        if (taken > Most)
        {
            throw Refuse.At(sink, words[Most - pointer].Span,
                $"{(instance.Lambda is null ? $"`{instance.Function.Name.Text}`" : "this lambda")} takes {taken} words, one per parameter{(pointer == 0 ? "" : " and the address its result is written at")}, past the {Most} registers of the calling convention",
                "Gather some of the values into a record, which a call passes as one address.", ErrorCodes.TooManyParameters);
        }

        foreach (var lambda in Captures(instance))
        {
            taken += lambda.Captures.Value.Count;
            if (taken > Most)
            {
                throw Refuse.At(sink, lambda.Span,
                    $"each local this lambda reads passes as a word of its own after the words of its call, which makes {taken}, past the {Most} registers of the calling convention",
                    "Read fewer locals in the lambda, or gather them into a record, which a call passes as one address.", ErrorCodes.TooManyParameters);
            }
        }

        if (instance is { Lambda: null, Function.Rec: { } rec } && program.Calls.Stacks(instance.Function) && ++taken > Most)
        {
            throw Refuse.At(sink, instance.Function.Span, rec,
                $"`{instance.Function.Name.Text}` stacks its own frames, and the level each runs at passes as a word after the words of its call, which makes {taken}, past the {Most} registers of the calling convention",
                "Gather some of the values into a record, which a call passes as one address.", ErrorCodes.TooManyParameters);
        }
    }

    /// <summary>The lambdas whose captures arrive with a call of <paramref name="instance"/>, in order: the lambda it is, or the one passed for each of its parameters.</summary>
    private static IEnumerable<HirLambda> Captures(FunctionInstance instance) =>
        instance.Lambda is { } lambda ? [lambda]
        : instance.Function.Signature.Parameters.Parameters.SelectMany(parameter =>
            CallGraph.Bound(instance, parameter)?.Lambda is { } passed ? [passed] : Array.Empty<HirLambda>());
}
