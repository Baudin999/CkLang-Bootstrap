using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Holds a function to the rule <see cref="Facts"/> rests on: only an assignment and a call's destination write a word
/// local. A local whose own bytes a location names, as a list's or a record's, is never a word too: never read,
/// assigned, a call's destination, a pointer a location goes through, or an index. So no address of a word local is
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
                $"compiler bug: {function.Name.Name} uses local {string.Join(", ", both)} as a word and by its bytes, which the proofs assume never happens");
        }
    }

    public IEnumerable<Use> VisitAssign(MirAssign assign) => [new(assign.Target, AsWord: true), .. assign.Value.Accept(this)];

    public IEnumerable<Use> VisitCheckBound(MirCheckBound check) => check.Index.Accept(this);

    public IEnumerable<Use> VisitCheckFits(MirCheckFits check) => check.Value.Accept(this);

    public IEnumerable<Use> VisitPut(MirPut put) => [.. Place(put.Target), .. put.Value.Accept(this)];

    public IEnumerable<Use> VisitCopy(MirCopy copy) =>
        [.. Location(copy.From), .. Location(copy.To), .. copy.Count is { } count ? Place(count) : Enumerable.Empty<Use>()];

    public IEnumerable<Use> VisitZero(MirZero zero) => Location(zero.To);

    public IEnumerable<Use> VisitGrow(MirGrow grow) => [.. grow.Index.Accept(this), .. Place(grow.Length)];

    public IEnumerable<Use> VisitExtend(MirExtend extend) => [.. extend.From.Accept(this), .. Place(extend.Length)];

    public IEnumerable<Use> VisitUse(MirUse use) => use.Operand.Accept(this);

    public IEnumerable<Use> VisitLeaf(MirLeaf leaf) => leaf.Arguments.SelectMany(argument => argument.Accept(this));

    public IEnumerable<Use> VisitLoad(MirLoad load) => Place(load.Source);

    public IEnumerable<Use> VisitAddress(MirAddress address) => Location(address.Of);

    public IEnumerable<Use> VisitRead(MirRead read) => [new(read.Local, AsWord: true)];

    public IEnumerable<Use> VisitConstant(MirConstant constant) => [];

    public IEnumerable<Use> VisitLoaded(MirLoaded loaded) => Place(loaded.Place);

    public IEnumerable<Use> VisitGoto(MirGoto jump) => [];

    public IEnumerable<Use> VisitBranch(MirBranch branch) => [.. branch.Test.Left.Accept(this), .. branch.Test.Right.Accept(this)];

    public IEnumerable<Use> VisitReturn(MirReturn ret) => ret.Value?.Accept(this) ?? [];

    public IEnumerable<Use> VisitRaise(MirRaise raise) => [];

    public IEnumerable<Use> VisitCall(MirCall call) =>
        [.. call.Arguments.SelectMany(argument => argument.Accept(this)), .. Word(call.Destination)];

    private static IEnumerable<Use> Place(MirPlace place) => Location(place.At);

    /// <summary>A location names its local by its bytes, or as the word that points at them; its index is a word.</summary>
    private static IEnumerable<Use> Location(MirLocation at) =>
        [new(at.Local, AsWord: at.Indirect), .. Word(at.Index)];

    private static IEnumerable<Use> Word(MirLocal? local) => local is { } word ? [new Use(word, AsWord: true)] : [];
}
