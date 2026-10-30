using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The terminator of <paramref name="block"/> as its LIR terminator, its operands lowered by <paramref name="lowering"/>.
/// Block i is the label `block{i}`, a branch compares as its test does, a return that ends block i begins at the code
/// point `return{i}`, and a call names its callee by the symbol of its function, function i taking <c>symbols[i]</c>.
/// </summary>
public sealed class TerminatorLowering(FunctionLowering lowering, IReadOnlyList<string> symbols, MirBlockId block) : IMirTerminatorVisitor<IrTerminator>
{
    private const string BlockStem = "block";
    private const string ReturnStem = "return";

    public static IrLabel Label(MirBlockId id) => new($"{BlockStem}{id.Index}");

    public IrTerminator VisitGoto(MirGoto jump) => new IrJump(Label(jump.Target));

    public IrTerminator VisitBranch(MirBranch branch) =>
        new IrBranch(new IrCompare(branch.Test.Operation, lowering.Word(branch.Test.Left), lowering.Word(branch.Test.Right)),
            Label(branch.Then), Label(branch.Else));

    public IrTerminator VisitReturn(MirReturn ret) => new IrReturn(ret.Value is { } value ? lowering.Word(value) : null, new($"{ReturnStem}{block.Index}"));

    public IrTerminator VisitRaise(MirRaise raise) => new IrRaise(raise.Kind);

    /// <summary>A call passes its words as <see cref="CallWords"/> says: the first in the argument registers, the rest on the stack.</summary>
    public IrTerminator VisitCall(MirCall call)
    {
        IReadOnlyList<IrOperand> words = [.. call.Arguments.Select(lowering.Word)];
        return new IrCall(symbols[call.Callee.Index], CallWords.InRegisters(words), lowering.OnStack(words),
            call.Destination is { } destination ? FunctionLowering.Slot(destination) : null, Label(call.Return));
    }
}
