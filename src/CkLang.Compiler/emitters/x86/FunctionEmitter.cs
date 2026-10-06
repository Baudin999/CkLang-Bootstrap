using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>Emits one IR function. Slot i lives at -8(i+1)(%rbp); every operation goes through %rax.</summary>
public sealed class FunctionEmitter : IIrInstructionVisitor, IIrTerminatorVisitor
{
    private readonly AsmWriter _writer;
    private readonly IrFunction _function;

    public FunctionEmitter(AsmWriter writer, IrFunction function)
    {
        _writer = writer;
        _function = function;
    }

    public static string RaiseSymbol(IrRaiseKind kind) => $".Lck_raise_{kind}";

    public void Emit() => _writer.Function(_function.Symbol, () =>
    {
        _writer.Op(Push, Rbp);
        _writer.Op(Mov, Rsp, Rbp);
        _writer.Op(Sub, AsmWriter.Immediate(FrameBytes()), Rsp);
        foreach (var block in _function.Blocks)
        {
            _writer.Label(Label(block.Label));
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(this);
            }

            block.Terminator.Accept(this);
        }
    });

    public void VisitConst(IrConst constant)
    {
        _writer.Op(Movabs, AsmWriter.Immediate(constant.Value), Rax);
        _writer.Op(Mov, Rax, Slot(constant.Target));
    }

    public void VisitCopy(IrCopy copy)
    {
        _writer.Op(Mov, Slot(copy.Source), Rax);
        _writer.Op(Mov, Rax, Slot(copy.Target));
    }

    public void VisitAdd(IrAdd add)
    {
        _writer.Op(Mov, Slot(add.Left), Rax);
        _writer.Op(X86Names.Add, Slot(add.Right), Rax);
        _writer.Op(Jo, RaiseSymbol(IrRaiseKind.IntegerOverflow));
        _writer.Op(Mov, Rax, Slot(add.Target));
    }

    public void VisitLess(IrLess less)
    {
        _writer.Op(Mov, Slot(less.Left), Rax);
        _writer.Op(Cmp, Slot(less.Right), Rax);
        _writer.Op(Setl, Al);
        _writer.Op(Movzbq, Al, Rax);
        _writer.Op(Mov, Rax, Slot(less.Target));
    }

    public void VisitJump(IrJump jump) => _writer.Op(Jmp, Label(jump.Target));

    public void VisitBranch(IrBranch branch)
    {
        _writer.Op(Cmpq, AsmWriter.Immediate(0), Slot(branch.Condition));
        _writer.Op(Jne, Label(branch.WhenTrue));
        _writer.Op(Jmp, Label(branch.WhenFalse));
    }

    public void VisitReturn(IrReturn ret)
    {
        _writer.Op(Mov, Slot(ret.Value), Rax);
        _writer.Op(Leave);
        _writer.Op(Ret);
    }

    public void VisitRaise(IrRaise raise) => _writer.Op(Jmp, RaiseSymbol(raise.Kind));

    private static string Slot(IrSlot slot) => AsmWriter.Memory(-(slot.Index + 1) * SlotBytes, Rbp);

    private int FrameBytes() =>
        (_function.SlotCount * SlotBytes + StackAlignment - 1) / StackAlignment * StackAlignment;

    private string Label(IrLabel label) => $".L{_function.Symbol}_{label.Name}";
}
