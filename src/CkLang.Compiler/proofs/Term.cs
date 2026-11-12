using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The value a claim checks, as its function computes it from the values its parameters arrive with: what a call that
/// passes known arguments knows of it. Each part is bound by what the facts knew of it where the claim is, so a test
/// before the claim keeps holding at every call. A term holds only parameters the function never writes, constants and
/// leaves over them, so it computes the same value wherever the claim is reached. The cases are closed.
/// </summary>
public abstract record Term
{
    private Term()
    {
    }

    /// <summary>The value of the parameter at <see cref="Index"/> among its function's, which lies in <see cref="Within"/> at the claim.</summary>
    public sealed record Parameter(int Index, Known Within) : Term;

    public sealed record Constant(Int128 Value) : Term;

    /// <summary>The answer <see cref="Operation"/> computes over <see cref="Operands"/>, which takes the place of its own operands.</summary>
    public sealed record Leaf(MirLeaf Operation, IReadOnlyList<Term> Operands) : Term;

    /// <summary>The value of <see cref="Inner"/>, which lies in <see cref="Within"/> at the claim.</summary>
    public sealed record Narrowed(Term Inner, Known Within) : Term;

    /// <summary>What is known of the value when the parameters arrive with <paramref name="arguments"/>, one for each.</summary>
    public Known Of(IReadOnlyList<Known> arguments)
    {
        if (this is Parameter parameter)
        {
            return arguments[parameter.Index].Meet(parameter.Within);
        }

        if (this is Constant constant)
        {
            return Known.Of(Interval.Exactly(constant.Value), []);
        }

        if (this is Narrowed narrowed)
        {
            return narrowed.Inner.Of(arguments).Meet(narrowed.Within);
        }

        var leaf = (Leaf)this;
        var operands = new List<Known>();
        foreach (var operand in leaf.Operands)
        {
            operands.Add(operand.Of(arguments));
        }

        return RvalueFacts.Leaf(leaf.Operation, operands);
    }

    /// <summary>
    /// This term at a call, which passes each parameter the value of the caller's term in <paramref name="terms"/>, known
    /// there as <paramref name="arguments"/> says: a term over the caller's parameters. Null when a parameter it reads
    /// arrives with a value the caller computes from more than its own parameters.
    /// </summary>
    public Term? Called(IReadOnlyList<Term?> terms, IReadOnlyList<Known> arguments)
    {
        if (this is Parameter parameter)
        {
            if (terms[parameter.Index] is not { } passed)
            {
                return null;
            }

            return new Narrowed(passed, parameter.Within.Meet(arguments[parameter.Index]));
        }

        if (this is Constant)
        {
            return this;
        }

        if (this is Narrowed narrowed)
        {
            if (narrowed.Inner.Called(terms, arguments) is not { } inner)
            {
                return null;
            }

            return narrowed with { Inner = inner };
        }

        var leaf = (Leaf)this;
        var operands = new List<Term>();
        foreach (var operand in leaf.Operands)
        {
            if (operand.Called(terms, arguments) is not { } called)
            {
                return null;
            }

            operands.Add(called);
        }

        return leaf with { Operands = operands };
    }

    /// <summary>Whether the value depends on a parameter, so a call may know more of it than its function does.</summary>
    public bool Reads()
    {
        if (this is Parameter)
        {
            return true;
        }

        if (this is Narrowed narrowed)
        {
            return narrowed.Inner.Reads();
        }

        return this is Leaf leaf && leaf.Operands.Any(operand => operand.Reads());
    }
}
