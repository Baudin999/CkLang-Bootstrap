using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits one IR function. Its prologue reserves its frame below the return address its call pushed, and %rsp is the
/// frame's base from then on: its slots lie in the registers the allocation gives them, or in the frame, at the offsets
/// the layout layer gave them. A return gives the frame back.
/// </summary>
public sealed class FunctionEmitter
{
    private readonly EmitTarget _target;
    private readonly IrFunction _function;
    private readonly FunctionLabels _labels;
    private readonly InstructionEmitter _instructions;
    private readonly int _reserved;

    public FunctionEmitter(AsmWriter writer, IrFunction function)
    {
        _function = function;
        _labels = new FunctionLabels(function.Symbol);
        _target = new EmitTarget(writer, Allocation.Of(function));
        _instructions = new InstructionEmitter(_target, _labels.Fresh);
        _reserved = function.Frame.Reserved(ReturnAddressBytes, StackAlignment);
    }

    /// <summary>Writes each block a jump lands on, in order; each ends by falling through to the next one written.</summary>
    public void Emit() => _target.Writer.Function(_function.Symbol, () =>
    {
        _target.Writer.Op(Sub, AsmWriter.Immediate(_reserved), Rsp);
        var threads = new Threads(_function);
        var blocks = _function.Blocks.Where(block => threads.Written(block.Label)).ToList();
        for (var index = 0; index < blocks.Count; index++)
        {
            var block = blocks[index];
            _target.Writer.Label(_labels.Of(block.Label));
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(_instructions);
            }

            IrLabel? next = index + 1 < blocks.Count ? blocks[index + 1].Label : null;
            block.Terminator.Accept(new TerminatorEmitter(_target, threads, _labels.Of, next, _reserved));
        }
    });
}
