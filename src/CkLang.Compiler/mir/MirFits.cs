using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The claim a check makes that an integer lies from <see cref="Min"/> to <see cref="Max"/> and, when
/// <see cref="NonZero"/> holds, is not 0: a value already held, as <see cref="MirCheckFits"/> holds it, its format
/// holding both bounds, or the answer an operation computes, as <see cref="MirLeaf.Fits"/> carries it, the format the
/// leaf works at holding both. A claim is written in its least form: <see cref="NonZero"/> holds only when 0 lies
/// strictly between the bounds, so a claim that 0 to 255 is not 0 is the claim of 1 to 255. <see cref="Claim"/> is the
/// source the claim is of: the expression whose value it checks, or, when <see cref="Count"/> holds, a source whose
/// count the compiler keeps, a loop's rounds, a comprehension's elements or a recursion's levels. A divisor's claim is
/// that it is not 0 and nothing else: its bounds are those of the type it is held as, which it keeps already. The
/// proofs remove a check whose claim they prove, and refuse the program at a narrowing's claim they leave, a value a
/// coercion holds in a smaller integer type, so only arithmetic's claims run. A value outside one raises
/// <see cref="Raises"/>: an answer past its type <see cref="RaiseKind.IntegerOverflow"/>, a float that rounds to no
/// integer of its type <see cref="RaiseKind.RoundedPastType"/>, a divisor of 0
/// <see cref="RaiseKind.DivideByZero"/> and a shift's amount outside its width <see cref="RaiseKind.ShiftPastWidth"/>,
/// unless <see cref="Answers"/> names a block: then the check that fails goes on there, and the raise is not taken.
/// <see cref="Type"/> is the integer type the claim is for, named by its leaf and never by an alias, so `Int` is `i64`:
/// the type a value must fit, a divisor's type, or the type a shift works at, which the warning at a claim the proofs
/// leave names. The Laws want every such claim proven or carried as an effect the program traps: this claim is the one
/// place either will take over.
/// </summary>
public sealed record MirFits(Int128 Min, Int128 Max, bool NonZero, SourceId Claim, bool Count, RaiseKind Raises, ConcreteInteger Type)
{
    /// <summary>
    /// The block a check that fails goes on at, which answers the failure as a value, as `T::checked(e)` answers the
    /// claims of e and `T::wrap(e)` cuts an overflow back; null when a failure raises <see cref="Raises"/>. The check
    /// leaves its block there, after the statements before it, so on that path the local a leaf assigns holds no answer
    /// until the block that answers writes it.
    /// </summary>
    public MirBlockId? Answers { get; init; }

    /// <summary>
    /// Whether the proofs show a claim that <see cref="Answers"/> fails wherever a path reaches it, so its block goes
    /// on at the answer there and the rest of the block never runs. <see cref="Deciding"/> makes it that jump.
    /// </summary>
    public bool Fails { get; init; }

    /// <summary>Whether <paramref name="value"/> holds this claim: it lies between its bounds, and is not 0 where the claim says so.</summary>
    public bool Holds(Int128 value)
    {
        if (value < Min || value > Max)
        {
            return false;
        }

        return !NonZero || value != 0;
    }
}
