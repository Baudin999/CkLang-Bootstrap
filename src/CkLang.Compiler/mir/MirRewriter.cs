namespace CkLang.Compiler.Mir;

/// <summary>
/// A walk over the MIR that rebuilds each node over the locals <see cref="Local"/> answers and the blocks
/// <see cref="Target"/> answers, so a pass that moves, merges or counts the locals of a function writes that one method,
/// one that moves its blocks writes the other, and one that changes more overrides the node it changes. Every node keeps
/// what it carries but its locals and the blocks it goes on to.
/// </summary>
public abstract class MirRewriter
    : IMirStatementVisitor<MirStatement>, IMirRvalueVisitor<MirRvalue>, IMirOperandVisitor<MirOperand>, IMirStepVisitor<MirStep>,
        IMirTerminatorVisitor<MirTerminator>
{
    /// <summary>The local that stands for <paramref name="local"/> in the rewritten node.</summary>
    protected abstract MirLocal Local(MirLocal local);

    /// <summary>
    /// The block that stands for <paramref name="block"/>, which a terminator goes on to or a failed claim answers at:
    /// the same block unless the pass moves blocks.
    /// </summary>
    protected virtual MirBlockId Target(MirBlockId block) => block;

    /// <summary><paramref name="block"/> with its statements and its terminator rewritten.</summary>
    protected MirBlock Block(MirBlock block) => block with { Statements = [.. block.Statements.Select(Statement)], Terminator = block.Terminator.Accept(this) };

    /// <summary><paramref name="statement"/> rewritten.</summary>
    protected MirStatement Statement(MirStatement statement) => statement.Accept(this);

    protected MirPlace Place(MirPlace place) => place with { Local = Local(place.Local), Steps = [.. place.Steps.Select(step => step.Accept(this))] };

    protected IReadOnlyList<MirOperand> Operands(IReadOnlyList<MirOperand> operands) => [.. operands.Select(operand => operand.Accept(this))];

    protected MirCompare Compare(MirCompare compare) => compare with { Left = compare.Left.Accept(this), Right = compare.Right.Accept(this) };

    /// <summary><paramref name="fits"/> answered at the block that stands for the one it answers at, when it names one.</summary>
    protected MirFits Fits(MirFits fits)
    {
        if (fits.Answers is not { } answers)
        {
            return fits;
        }

        return fits with { Answers = Target(answers) };
    }

    public virtual MirStatement VisitAssign(MirAssign assign) => assign with { Target = Local(assign.Target), Value = assign.Value.Accept(this) };

    public virtual MirStatement VisitCheckFits(MirCheckFits check) => check with { Value = check.Value.Accept(this), Fits = Fits(check.Fits) };

    public virtual MirStatement VisitPut(MirPut put) => put with { Target = Place(put.Target), Value = put.Value.Accept(this) };

    public virtual MirStatement VisitCopy(MirCopy copy) => copy with { From = Place(copy.From), To = Place(copy.To) };

    public virtual MirStatement VisitZero(MirZero zero) => zero with { List = Place(zero.List) };

    public virtual MirStatement VisitCheckBound(MirCheckBound check) => check with { Slot = (MirIndex)check.Slot.Accept(this) };

    public virtual MirStatement VisitMark(MirMark mark) => mark with { List = Place(mark.List), Slot = mark.Slot.Accept(this) };

    public virtual MirStatement VisitOccupy(MirOccupy occupy) => occupy with { List = Place(occupy.List) };

    public virtual MirStatement VisitFresh(MirFresh fresh) => fresh with { Local = Local(fresh.Local) };

    public virtual MirRvalue VisitUse(MirUse use) => use with { Operand = use.Operand.Accept(this) };

    public virtual MirRvalue VisitLeaf(MirLeaf leaf)
    {
        var arguments = Operands(leaf.Arguments);
        if (leaf.Fits is not { } fits)
        {
            return leaf with { Arguments = arguments };
        }

        return leaf with { Arguments = arguments, Fits = Fits(fits) };
    }

    public virtual MirRvalue VisitFloat(MirFloat number) => number with { Arguments = Operands(number.Arguments) };

    public virtual MirRvalue VisitToFloat(MirToFloat conversion) => conversion with { Value = conversion.Value.Accept(this) };

    public virtual MirRvalue VisitLoad(MirLoad load) => load with { Source = Place(load.Source) };

    public virtual MirRvalue VisitAddress(MirAddress address) => address with { Of = Place(address.Of) };

    public virtual MirRvalue VisitStaticAddress(MirStaticAddress address) => address;

    public virtual MirRvalue VisitFirstEmpty(MirFirstEmpty first) => first with { List = Place(first.List) };

    public virtual MirRvalue VisitFilled(MirFilled filled) => filled with { List = Place(filled.List), Slot = filled.Slot.Accept(this) };

    public virtual MirRvalue VisitEntrySpan(MirEntrySpan span) => span with { Record = Place(span.Record) };

    public virtual MirRvalue VisitEntryName(MirEntryName name) => name with { Record = name.Record.Accept(this) };

    public virtual MirOperand VisitRead(MirRead read) => read with { Local = Local(read.Local) };

    public virtual MirOperand VisitConstant(MirConstant constant) => constant;

    public virtual MirOperand VisitLoaded(MirLoaded loaded) => loaded with { Place = Place(loaded.Place) };

    public virtual MirOperand VisitClosure(MirClosure closure) => closure with { Captures = Operands(closure.Captures) };

    public virtual MirStep VisitField(MirField field) => field;

    public virtual MirStep VisitVariant(MirVariant variant) => variant;

    public virtual MirStep VisitTag(MirTag tag) => tag;

    public virtual MirStep VisitIndex(MirIndex index) => index with { Index = index.Index.Accept(this) };

    public virtual MirStep VisitDeref(MirDeref deref) => deref;

    public virtual MirTerminator VisitGoto(MirGoto jump) => jump with { Target = Target(jump.Target) };

    public virtual MirTerminator VisitBranch(MirBranch branch) =>
        branch with { Test = Compare(branch.Test), Then = Target(branch.Then), Else = Target(branch.Else) };

    public virtual MirTerminator VisitReturn(MirReturn ret) => ret with { Value = ret.Value?.Accept(this) };

    public virtual MirTerminator VisitRaise(MirRaise raise) => raise;

    public virtual MirTerminator VisitSystemCall(MirSystemCall call)
    {
        var destination = call.Destination;
        if (destination is { } local)
        {
            destination = Local(local);
        }

        var failed = call.Failed;
        if (failed is { } block)
        {
            failed = Target(block);
        }

        return call with
        {
            Operands = Operands(call.Operands),
            Destination = destination,
            Return = Target(call.Return),
            Failures = [.. call.Failures.Select(failure => failure with { To = Target(failure.To) })],
            Failed = failed,
        };
    }

    public virtual MirTerminator VisitPause(MirPause pause) => pause.Resume is { } resume ? pause with { Resume = Target(resume) } : pause;

    public virtual MirTerminator VisitCall(MirCall call)
    {
        var destination = call.Destination;
        if (destination is { } local)
        {
            destination = Local(local);
        }

        return call with { Arguments = Operands(call.Arguments), Destination = destination, Return = Target(call.Return) };
    }
}
