using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>A statement as its one instruction, each local a slot as wide as <paramref name="locals"/> declares it.</summary>
public sealed class StatementLowering(IReadOnlyList<MirLocalDeclaration> locals) : IMirStatementVisitor<IrInstruction>
{
    public IrInstruction VisitAssign(MirAssign assign) =>
        assign.Value.Accept(new RvalueLowering(OperandLowering.Slot(assign.Target), new IrScalar(locals[assign.Target.Index].Slot.Bytes, Signed: true)));

    public IrInstruction VisitCheckFits(MirCheckFits check) =>
        new IrNarrow(check.Value.Accept(OperandLowering.Instance), new IrOperand.Constant(check.Min), new IrOperand.Constant(check.Max));
}
