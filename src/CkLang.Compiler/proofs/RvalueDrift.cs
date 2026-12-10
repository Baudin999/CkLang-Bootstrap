using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What the value an assignment computes holds against the head of the loop at <paramref name="head"/>, or null when
/// that is not known. A local read holds what it holds there; a sum moves the first operand that holds anything there by
/// the other's values, and a difference moves its first operand back by its second's. A leaf's answer is exact, so the
/// move is exact too: an answer its check refuses never runs on. A leaf that wraps moves nothing it is known to.
/// </summary>
public sealed class RvalueDrift(Facts facts, MirBlockId head) : IMirRvalueVisitor<Drift?>
{
    public Drift? VisitUse(MirUse use) => Of(use.Operand);

    public Drift? VisitLeaf(MirLeaf leaf) => leaf switch
    {
        { Wraps: true } => null,
        { Operation: FloorOperation.Add, Arguments: [var left, var right] } =>
            Of(left)?.Plus(facts.Of(right).Integer) ?? Of(right)?.Plus(facts.Of(left).Integer),
        { Operation: FloorOperation.Subtract, Arguments: [var left, var right] } => Of(left)?.Minus(facts.Of(right).Integer),
        _ => null,
    };

    /// <summary>A float is no integer, so it moves no local.</summary>
    public Drift? VisitFloat(MirFloat number) => null;

    /// <summary>A float is no integer, so it moves no local.</summary>
    public Drift? VisitToFloat(MirToFloat conversion) => null;

    public Drift? VisitLoad(MirLoad load) => null;

    public Drift? VisitAddress(MirAddress address) => null;

    public Drift? VisitStaticAddress(MirStaticAddress address) => null;

    public Drift? VisitFirstEmpty(MirFirstEmpty first) => null;

    public Drift? VisitFilled(MirFilled filled) => null;

    public Drift? VisitEntrySpan(MirEntrySpan span) => null;

    public Drift? VisitEntryName(MirEntryName name) => null;

    private Drift? Of(MirOperand operand) => operand is MirRead read ? facts.Since(head, read.Local) : null;
}
