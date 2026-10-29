using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// A terminator as its LIR terminator, its operands lowered by <paramref name="lowering"/>. Block i is the label
/// `block{i}`, a branch compares as its test does, and a call names its callee by the symbol of its function, function i
/// taking <c>symbols[i]</c>.
/// </summary>
public sealed class TerminatorLowering(FunctionLowering lowering, IReadOnlyList<string> symbols) : IMirTerminatorVisitor<IrTerminator>
{
    private const string BlockStem = "block";

    public static IrLabel Label(MirBlockId id) => new($"{BlockStem}{id.Index}");

    public IrTerminator VisitGoto(MirGoto jump) => new IrJump(Label(jump.Target));

    public IrTerminator VisitBranch(MirBranch branch) =>
        new IrBranch(new IrCompare(branch.Test.Operation, lowering.Word(branch.Test.Left), lowering.Word(branch.Test.Right)),
            Label(branch.Then), Label(branch.Else));

    public IrTerminator VisitReturn(MirReturn ret) => new IrReturn(ret.Value is { } value ? lowering.Word(value) : null);

    public IrTerminator VisitRaise(MirRaise raise) => new IrRaise(raise.Kind);

    public IrTerminator VisitCall(MirCall call) =>
        new IrCall(symbols[call.Callee.Index], [.. call.Arguments.Select(lowering.Word)],
            call.Destination is { } destination ? FunctionLowering.Slot(destination) : null, Label(call.Return));
}
