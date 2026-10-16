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
        new IrNarrow(check.Value.Accept(OperandLowering.Instance), new IrOperand.Constant(check.Min), new IrOperand.Constant(check.Max));
}
