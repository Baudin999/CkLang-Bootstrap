using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What a function's proofs know of each function it may call, function i at i: <see cref="Functions"/>, its MIR;
/// what it proves of its parameters on each of its answers when it answers a Bool; and the term of the word it returns
/// over its parameters. A callee not proven yet, on a call cycle with its caller, has neither.
/// </summary>
public sealed class Callees(IReadOnlyList<MirFunction> functions, IReadOnlyList<Implication<int>?> guards, IReadOnlyList<Term?> results)
{
    public IReadOnlyList<MirFunction> Functions => functions;

    /// <summary>
    /// What the callee of <paramref name="call"/> proves of its parameters on each of its answers, or null when it
    /// proves nothing: an operation of an effect is answered by the world, whatever its provider's body says.
    /// </summary>
    public Implication<int>? Guard(MirCall call)
    {
        if (call.Operation)
        {
            return null;
        }

        return guards[call.Callee.Index];
    }

    /// <summary>
    /// The term of the word the callee of <paramref name="call"/> returns, or null when it has none: an operation of an
    /// effect is answered by the world, whatever its provider's body says.
    /// </summary>
    public Term? Result(MirCall call)
    {
        if (call.Operation)
        {
            return null;
        }

        return results[call.Callee.Index];
    }
}
