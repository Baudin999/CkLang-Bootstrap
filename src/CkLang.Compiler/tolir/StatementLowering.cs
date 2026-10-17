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
            copy.Count is { } count ? OperandLowering.Place(count) : null, copy.Stride);

    public IrInstruction VisitCheckRead(MirCheckRead check) => new IrCheckRead(OperandLowering.Word(check.Index), OperandLowering.Place(check.Length));

    public IrInstruction VisitCheckWrite(MirCheckWrite check) =>
        new IrCheckWrite(OperandLowering.Word(check.Index), OperandLowering.Place(check.Length), check.Capacity);

    public IrInstruction VisitReserveWrite(MirReserveWrite reserve) =>
        new IrReserveWrite(OperandLowering.Word(reserve.Index), OperandLowering.Place(reserve.Length), reserve.Capacity);
}
