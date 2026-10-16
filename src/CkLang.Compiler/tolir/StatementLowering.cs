using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>A statement as its one instruction, every slot a word stored as <paramref name="word"/> says.</summary>
public sealed class StatementLowering(IrScalar word) : IMirStatementVisitor<IrInstruction>
{
    public IrInstruction VisitAssign(MirAssign assign) => assign.Value.Accept(new RvalueLowering(OperandLowering.Slot(assign.Target), word));

    /// <summary>The bounds of the type inside the word, which holds every value a word holds.</summary>
    public IrInstruction VisitCheckFits(MirCheckFits check)
    {
        var bounds = IntegerType.LoweringWord;
        return new IrNarrow(check.Value.Accept(OperandLowering.Instance), new IrOperand.Constant((long)Int128.Max(check.Type.Min, bounds.Min)),
            new IrOperand.Constant((long)Int128.Min(check.Type.Max, bounds.Max)));
    }
}
