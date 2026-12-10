using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Holds a function to the rule <see cref="Facts"/> rests on: only an assignment and a call's destination write a word
/// local. A local whose own bytes a place names, as a list's or a record's, is never a word too: never read,
/// assigned, a call's destination, a pointer a place goes through, or an index. So no address of a word local is
/// taken, and no statement that writes bytes writes a word local. A function that breaks it is a compiler bug.
/// </summary>
public sealed class Addressing
    : IMirStatementVisitor<IEnumerable<Addressing.Use>>, IMirRvalueVisitor<IEnumerable<Addressing.Use>>,
        IMirOperandVisitor<IEnumerable<Addressing.Use>>, IMirTerminatorVisitor<IEnumerable<Addressing.Use>>
{
    /// <summary>One use of <see cref="Local"/>: as a word, or by its own bytes.</summary>
    public readonly record struct Use(MirLocal Local, bool AsWord);

    public static void Hold(MirFunction function)
    {
        var walk = new Addressing();
        var uses = function.Blocks.SelectMany(block => block.Statements.SelectMany(statement => statement.Accept(walk))
            .Concat(block.Terminator.Accept(walk))).ToList();
        var words = uses.Where(use => use.AsWord).Select(use => use.Local).ToHashSet();
        var both = uses.Where(use => !use.AsWord && words.Contains(use.Local)).Select(use => use.Local.Index).Distinct().ToList();
        if (both.Count > 0)
        {
            throw new InvalidOperationException(
                $"compiler bug: {function.Name.Label} uses local {string.Join(", ", both)} as a word and by its bytes, which the proofs assume never happens");
        }
    }

    public IEnumerable<Use> VisitAssign(MirAssign assign) => [new(assign.Target, AsWord: true), .. assign.Value.Accept(this)];

    public IEnumerable<Use> VisitCheckBound(MirCheckBound check) => check.Slot.Index.Accept(this);

    public IEnumerable<Use> VisitCheckFits(MirCheckFits check) => check.Value.Accept(this);

    public IEnumerable<Use> VisitPut(MirPut put) => [.. Place(put.Target), .. put.Value.Accept(this)];

    public IEnumerable<Use> VisitCopy(MirCopy copy) =>
        [.. Place(copy.From), .. Place(copy.To)];

    public IEnumerable<Use> VisitZero(MirZero zero) => Place(zero.List);

    public IEnumerable<Use> VisitMark(MirMark mark) => [.. Place(mark.List), .. mark.Slot.Accept(this)];

    public IEnumerable<Use> VisitOccupy(MirOccupy occupy) => Place(occupy.List);

    /// <summary>A local starting a new value takes no address and reads none.</summary>
    public IEnumerable<Use> VisitFresh(MirFresh fresh) => [];

    public IEnumerable<Use> VisitUse(MirUse use) => use.Operand.Accept(this);

    public IEnumerable<Use> VisitLeaf(MirLeaf leaf) => leaf.Arguments.SelectMany(argument => argument.Accept(this));

    public IEnumerable<Use> VisitFloat(MirFloat number) => number.Arguments.SelectMany(argument => argument.Accept(this));

    public IEnumerable<Use> VisitToFloat(MirToFloat conversion) => conversion.Value.Accept(this);

    public IEnumerable<Use> VisitLoad(MirLoad load) => Place(load.Source);

    public IEnumerable<Use> VisitAddress(MirAddress address) => Place(address.Of);

    public IEnumerable<Use> VisitStaticAddress(MirStaticAddress address) => [];

    public IEnumerable<Use> VisitFirstEmpty(MirFirstEmpty first) => Place(first.List);

    public IEnumerable<Use> VisitFilled(MirFilled filled) => [.. Place(filled.List), .. filled.Slot.Accept(this)];

    public IEnumerable<Use> VisitEntrySpan(MirEntrySpan span) => Place(span.Record);

    public IEnumerable<Use> VisitEntryName(MirEntryName name) => name.Record.Accept(this);

    public IEnumerable<Use> VisitRead(MirRead read) => [new(read.Local, AsWord: true)];

    public IEnumerable<Use> VisitConstant(MirConstant constant) => [];

    public IEnumerable<Use> VisitLoaded(MirLoaded loaded) => Place(loaded.Place);

    /// <summary>The proofs run after closure conversion, which spreads every closure into the words it carries.</summary>
    public IEnumerable<Use> VisitClosure(MirClosure closure) => throw ClosureConversion.Remaining();

    public IEnumerable<Use> VisitGoto(MirGoto jump) => [];

    public IEnumerable<Use> VisitBranch(MirBranch branch) => [.. branch.Test.Left.Accept(this), .. branch.Test.Right.Accept(this)];

    public IEnumerable<Use> VisitReturn(MirReturn ret) => ret.Value?.Accept(this) ?? [];

    public IEnumerable<Use> VisitRaise(MirRaise raise) => [];

    public IEnumerable<Use> VisitSystemCall(MirSystemCall call) => [.. call.Operands.SelectMany(operand => operand.Accept(this)), .. Word(call.Destination)];

    public IEnumerable<Use> VisitPause(MirPause pause) => [];

    public IEnumerable<Use> VisitCall(MirCall call) =>
        [.. call.Arguments.SelectMany(argument => argument.Accept(this)), .. Word(call.Destination)];

    /// <summary>A place names its local by its bytes, or as the word that points at them; an index it reads is a word.</summary>
    private IEnumerable<Use> Place(MirPlace place) =>
        [new(place.Local, AsWord: place.Steps is [MirDeref, ..]), .. place.Steps.OfType<MirIndex>().SelectMany(step => step.Index.Accept(this))];

    private static IEnumerable<Use> Word(MirLocal? local) => local is { } word ? [new Use(word, AsWord: true)] : [];
}
