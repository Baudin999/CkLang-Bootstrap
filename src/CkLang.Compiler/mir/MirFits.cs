using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The claim a check makes that an integer lies from <see cref="Min"/> to <see cref="Max"/>: a value already held, as
/// <see cref="MirCheckFits"/> holds it, its format holding both bounds, or the answer an operation computes, as
/// <see cref="MirLeaf.Fits"/> carries it, the format the leaf works at holding both. <see cref="Claim"/> is the source
/// the claim is of: the expression whose value it checks, or, when <see cref="Count"/> holds, a source whose count the
/// compiler keeps, a loop's rounds, a comprehension's elements or a recursion's levels. The proofs remove a check whose
/// claim they prove. A value past it raises <see cref="RaiseKind.IntegerOverflow"/> today, where the Laws want every
/// such claim proven or carried as an effect the program traps: this claim is the one place either will take over.
/// </summary>
public sealed record MirFits(Int128 Min, Int128 Max, SourceId Claim, bool Count);
