namespace CkLang.Compiler.Proofs;

/// <summary>
/// What <see cref="Function"/> requires of every call of it: that <see cref="Value"/>, a term that reads its
/// parameters, lies in the bound of <see cref="Claim"/>, a claim the function cannot prove from its parameters alone.
/// The claim is the function's own, or a callee's that it passes on, whose arguments it computes from its own
/// parameters: then it holds one requirement for each shape of term its calls pass on, whatever the number of calls.
/// </summary>
public sealed record Requirement
{
    private Requirement(string function, Proof claim, Term value)
    {
        Function = function;
        Claim = claim;
        Value = value;
    }

    public string Function { get; }

    public Proof Claim { get; }

    public Term Value { get; }

    /// <summary>
    /// What <paramref name="function"/> requires of its callers when <paramref name="value"/>, the term of what
    /// <paramref name="claim"/> checks, reads a parameter; null when it has no term or reads none, since then no call's
    /// values bound it, and the claim is judged in the function where it is.
    /// </summary>
    public static Requirement? Of(string function, Proof claim, Term? value)
    {
        if (value is null)
        {
            return null;
        }

        if (!value.Reads())
        {
            return null;
        }

        return new(function, claim, value);
    }

    /// <summary>
    /// This requirement and <paramref name="other"/>, of the same claim and the same shape of term, as one: its term
    /// joined with the other's, which holds wherever either does and reads the parameters either reads.
    /// </summary>
    public Requirement Joined(Requirement other) => new(Function, Claim, Value.Joined(other.Value));
}
