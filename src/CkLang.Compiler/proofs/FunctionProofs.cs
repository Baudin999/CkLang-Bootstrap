using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The proofs of one function. Facts flow forward over its blocks from the entry to where each block starts, as
/// <see cref="Starts"/> finds them. Then each check is held to the facts before it, a proven one is removed, and one
/// that is not stays: a proven check statement goes whole, and a leaf whose check is proven stays without it. A block no
/// edge reaches is held to what holds everywhere, what each local's type holds. Then the blocks no path from the entry
/// reaches any more go, as <see cref="ReachedBlocks"/> says. The function is first held to
/// <see cref="Addressing"/>, and every write and argument to the types of the locals it reaches, the rules every fact
/// rests on.
/// </summary>
public static class FunctionProofs
{
    /// <summary>
    /// The function proven. A call's argument a parameter of <paramref name="functions"/>' callee does not hold is a
    /// compiler bug, since the callee's facts rest on its parameters' types. Each type is read from <paramref name="types"/>.
    /// </summary>
    public static ProvenFunction Prove(MirFunction function, IReadOnlyList<MirFunction> functions, TypeTable types, ErrorSink sink)
    {
        Addressing.Hold(function);
        var starts = Starts.Of(function, functions, types);
        var proofs = new List<Proof>();
        var calls = new List<(MirFunctionId Callee, Interval Takes)>();
        Interval? returns = null;
        var blocks = function.Blocks.Select((block, index) =>
        {
            var facts = starts[index]?.Copy() ?? Facts.Entry(function, types);
            var kept = new List<MirStatement>();
            foreach (var statement in block.Statements)
            {
                var proof = statement.Accept(new StatementFacts(facts, function.Name.Label));
                if (proof is not null)
                {
                    proofs.Add(proof with { Reached = proof.Reached && starts[index] is not null });
                }

                if (proof?.Fact is null)
                {
                    kept.Add(statement);
                }
                else if (statement is MirAssign { Value: MirLeaf leaf } assign)
                {
                    kept.Add(assign with { Value = leaf with { Fits = null } });
                }
            }

            if (block.Terminator is MirCall call)
            {
                Arguments(function, call, functions[call.Callee.Index], facts, types);
                if (call.Destination is { } destination)
                {
                    calls.Add((call.Callee, facts.Declared(destination).Range));
                }
            }
            else if (block.Terminator is MirReturn { Value: { } value })
            {
                var returned = facts.Of(value).Range;
                returns = returns is { } before ? before.Hull(returned) : returned;
            }

            return block with { Statements = kept };
        }).ToList();
        return new(ReachedBlocks.Of(function with { Blocks = blocks }), [.. proofs.OrderBy(proof => sink.Resolve(proof.At).Span.Start)], returns, calls);
    }

    /// <summary>Each argument of <paramref name="call"/> lies in the type of the parameter of <paramref name="callee"/> it arrives in.</summary>
    private static void Arguments(MirFunction function, MirCall call, MirFunction callee, Facts facts, TypeTable types)
    {
        if (call.Arguments.Count != callee.Parameters.Count)
        {
            throw new InvalidOperationException($"compiler bug: {function.Name.Label} passes {call.Arguments.Count} words to {callee.Name.Label}, "
                + $"which takes {callee.Parameters.Count}");
        }

        foreach (var (argument, parameter) in call.Arguments.Zip(callee.Parameters))
        {
            var known = facts.Of(argument).Range;
            if (!known.Inside(Interval.Of(types[callee.Locals[parameter.Index].Type])))
            {
                throw new InvalidOperationException($"compiler bug: {function.Name.Label} passes {callee.Name.Label} a value known only in "
                    + $"{known.Lo} to {known.Hi}, which its parameter {callee.Locals[parameter.Index].Name} does not hold");
            }
        }
    }
}
