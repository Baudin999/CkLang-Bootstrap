using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>A terminator as its LIR terminator. Block i is the label `block{i}`, and a Bool condition is tested against 0.</summary>
public sealed class TerminatorLowering : IMirTerminatorVisitor<IrTerminator>
{
    private const string BlockStem = "block";

    public static TerminatorLowering Instance { get; } = new();

    private TerminatorLowering()
    {
    }

    public IrLabel Label(MirBlockId id) => new($"{BlockStem}{id.Index}");

    public IrTerminator VisitGoto(MirGoto jump) => new IrJump(Label(jump.Target));

    public IrTerminator VisitBranch(MirBranch branch) =>
        new IrBranch(new IrCompare(FloorOperation.NotEqual, Lower(branch.Condition), new IrOperand.Constant(0)), Label(branch.Then), Label(branch.Else));

    public IrTerminator VisitReturn(MirReturn ret) => new IrReturn(Lower(ret.Value));

    public IrTerminator VisitRaise(MirRaise raise) => new IrRaise(raise.Kind);

    public IrTerminator VisitCall(MirCall call) =>
        new IrCall(call.Callee, [.. call.Arguments.Select(Lower)], OperandLowering.Slot(call.Destination), Label(call.Return));

    private IrOperand Lower(MirOperand operand) => operand.Accept(OperandLowering.Instance);
}
