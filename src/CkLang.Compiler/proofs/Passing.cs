using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What one call, the terminator at <paramref name="at"/>, passes its callee, as the facts and the terms at its end
/// know it: the value of each argument and its term over the caller's parameters, and, of an argument that passes a
/// value stored in bytes by its address, the same of each scalar the callee reads through it.
/// </summary>
public sealed class Passing(IReadOnlyList<MirOperand> arguments, Facts facts, Terms terms, ProgramPoint at)
{
    /// <summary>What is known of the argument at <paramref name="index"/>.</summary>
    public Known Of(int index) => facts.Of(arguments[index]);

    /// <summary>The term of the argument at <paramref name="index"/> over the caller's parameters, or null when it has none.</summary>
    public Term? TermOf(int index) => terms.Of(arguments[index], facts, at);

    /// <summary>
    /// What is known of the scalar the callee reads at <paramref name="read"/>, a place through the address the argument
    /// at <paramref name="index"/> passes.
    /// </summary>
    public Known Field(int index, MirPlace read) => facts.Place(Along(index, read));

    /// <summary>The term of that scalar over the caller's parameters, or null when it has none.</summary>
    public Term? FieldTerm(int index, MirPlace read) => terms.Of(Along(index, read), facts, at);

    /// <summary>
    /// The caller's place of the scalar the callee reads at <paramref name="read"/> through the address the argument at
    /// <paramref name="index"/> passes: inside the place the caller took that address of, or through the address a
    /// local of its own holds.
    /// </summary>
    private MirPlace Along(int index, MirPlace read)
    {
        if (arguments[index] is not MirRead argument)
        {
            throw new InvalidOperationException($"compiler bug: a call passes {arguments[index]} where its callee reads through an address");
        }

        if (terms.Pointed(argument.Local) is not { } at)
        {
            return read with { Local = argument.Local };
        }

        return new MirPlace(at.Local, read.Type, [.. at.Steps, .. read.Steps.Skip(1)]);
    }
}
