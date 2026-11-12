using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One claim <see cref="Check"/> makes in <see cref="Function"/> of the source at <see cref="At"/>, and what is known
/// of the value it checks that proves it, or null when it is not proven and the check runs. The check is a
/// <see cref="MirCheckBound"/>, a <see cref="MirCheckFits"/>, or the assignment of a <see cref="MirLeaf"/> that
/// carries its own. <see cref="Reached"/> says whether the facts let any path reach it: a check in a block no edge
/// reaches, or of a value known by none, never runs, so it never fails. <see cref="Range"/> is every value the proofs
/// leave the checked value, proven or not. <see cref="ProofText"/> words it.
/// </summary>
public sealed record Proof(string Function, SourceId At, MirStatement Check, Known? Fact, bool Reached, Interval Range)
{
    /// <summary>Whether the claim may fail when the program runs: it is not proven, and a path reaches it.</summary>
    public bool Open => Fact is null && Reached;

    /// <summary>
    /// Whether a failure of the claim is answered as a value, as `T::checked(e)` answers each of e's and `T::wrap(e)`
    /// cuts an overflow of e back, and raises nothing.
    /// </summary>
    public bool Answered => MirExits.Answers(Check) is not null;

    /// <summary>
    /// What is known of the checked value that shows the claim fails whenever a path reaches it: values, none of which
    /// lies in its bounds; null when it may hold.
    /// </summary>
    public Known? Refutes { get; init; }

    /// <summary>
    /// Whether the claim is answered and fails whenever it is reached, so the path past it is dead: its block goes on
    /// at the block that answers it, and no check runs.
    /// </summary>
    public bool Fails => Answered && Refutes is not null;

    /// <summary>
    /// The claim that a value a coercion narrows fits the narrower integer type, or null for any other claim. A value
    /// already held fits its own type, so a <see cref="MirCheckFits"/> that may overflow claims a narrowing; a leaf's own
    /// claim narrows when its bounds are not those of the format the leaf works at.
    /// </summary>
    public MirFits? Narrowing => Check switch
    {
        MirCheckFits { Fits: { Raises: RaiseKind.IntegerOverflow } fits } => fits,
        MirAssign { Value: MirLeaf { Fits: { Raises: RaiseKind.IntegerOverflow } fits } leaf } when fits.Min != leaf.At.Min || fits.Max != leaf.At.Max => fits,
        _ => null,
    };
}
