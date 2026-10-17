using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// A terminator as its LIR terminator. Block i is the label `block{i}`, a branch compares as its test does, and a call
/// names its callee by the symbol of its function, function i taking <c>symbols[i]</c>.
/// </summary>
public sealed class TerminatorLowering(IReadOnlyList<string> symbols) : IMirTerminatorVisitor<IrTerminator>
{
    private const string BlockStem = "block";

    public IrLabel Label(MirBlockId id) => new($"{BlockStem}{id.Index}");

    public IrTerminator VisitGoto(MirGoto jump) => new IrJump(Label(jump.Target));

    public IrTerminator VisitBranch(MirBranch branch) =>
        new IrBranch(new IrCompare(branch.Test.Operation, OperandLowering.Word(branch.Test.Left), OperandLowering.Word(branch.Test.Right)),
            Label(branch.Then), Label(branch.Else));

    public IrTerminator VisitReturn(MirReturn ret) => new IrReturn(ret.Value is { } value ? OperandLowering.Word(value) : null);

    public IrTerminator VisitRaise(MirRaise raise) => new IrRaise(raise.Kind);

    public IrTerminator VisitCall(MirCall call) =>
        new IrCall(symbols[call.Callee.Index], [.. call.Arguments.Select(OperandLowering.Word)],
            call.Destination is { } destination ? OperandLowering.Slot(destination) : null, Label(call.Return));
}
