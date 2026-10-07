using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits how each block ends. A function keeps no frame, so a return is its value in %rax and `ret`, and the return
/// address `call` pushes is the only thing a call puts on the stack.
/// </summary>
public sealed class TerminatorEmitter(EmitTarget output, Func<IrLabel, string> label)
    : IIrTerminatorVisitor
{
    private readonly AsmWriter _writer = output.Writer;
    private readonly Addresses _addresses = output.Addresses;

    public void VisitJump(IrJump jump) => _writer.Op(Jmp, label(jump.Target));

    public void VisitBranch(IrBranch branch)
    {
        _writer.Op(Cmpq, AsmWriter.Immediate(0), _addresses.Slot(branch.Condition));
        _writer.Op(Jne, label(branch.WhenTrue));
        _writer.Op(Jmp, label(branch.WhenFalse));
    }

    public void VisitReturn(IrReturn ret)
    {
        if (ret.Value is { } value)
        {
            _writer.Op(Mov, _addresses.Slot(value), Rax);
        }

        _writer.Op(Ret);
    }

    public void VisitRaise(IrRaise raise) => _writer.Op(Jmp, X86Emitter.RaiseSymbol(raise.Kind));

    public void VisitCall(IrCall call)
    {
        _writer.Op(Call, call.Callee);
        if (call.Result is { } result)
        {
            _writer.Op(Mov, Rax, _addresses.Slot(result));
        }

        _writer.Op(Jmp, label(call.Continue));
    }
}
