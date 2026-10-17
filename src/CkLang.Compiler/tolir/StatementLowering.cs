using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>A statement as its one instruction.</summary>
public sealed class StatementLowering : IMirStatementVisitor<IrInstruction>
{
    public static StatementLowering Instance { get; } = new();

    private StatementLowering()
    {
    }

    public IrInstruction VisitAssign(MirAssign assign) => assign.Value.Accept(new RvalueLowering(OperandLowering.Slot(assign.Target)));

    public IrInstruction VisitCheckFits(MirCheckFits check) =>
        new IrNarrow(OperandLowering.Word(check.Value), new IrOperand.Constant(check.Min), new IrOperand.Constant(check.Max));

    public IrInstruction VisitPut(MirPut put) => new IrPut(OperandLowering.Place(put.Target), OperandLowering.Word(put.Value));

    public IrInstruction VisitCopy(MirCopy copy) =>
        new IrCopy(OperandLowering.Location(copy.From), OperandLowering.Location(copy.To), copy.Size,
            copy.Count is { } count ? OperandLowering.Place(count) : null, copy.Stride, copy.Head);

    public IrInstruction VisitZero(MirZero zero) => new IrZero(OperandLowering.Location(zero.To), zero.Size);

    public IrInstruction VisitCheckBound(MirCheckBound check) => new IrCheckBound(OperandLowering.Word(check.Index), check.Capacity, check.Kind);

    public IrInstruction VisitGrow(MirGrow grow) => new IrGrow(OperandLowering.Word(grow.Index), OperandLowering.Place(grow.Length));

    public IrInstruction VisitExtend(MirExtend extend) => new IrExtend(OperandLowering.Word(extend.From), extend.Count, OperandLowering.Place(extend.Length));
}
