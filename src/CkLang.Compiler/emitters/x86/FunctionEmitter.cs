using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits one IR function: its <see cref="FunctionFrame"/>'s entry, then its blocks. Its slots lie in the registers the
/// allocation gives them, or in the frame, at the offsets the layout layer gave them.
/// </summary>
public sealed class FunctionEmitter
{
    private readonly EmitTarget _target;
    private readonly IrFunction _function;
    private readonly FunctionLabels _labels;
    private readonly InstructionEmitter _instructions;
    private readonly FunctionFrame _frame;

    public FunctionEmitter(AsmWriter writer, IrFunction function)
    {
        _function = function;
        _labels = new FunctionLabels(function.Symbol);
        var allocation = Allocation.Of(function);
        _target = new EmitTarget(writer, allocation);
        _instructions = new InstructionEmitter(_target, _labels.Fresh);
        _frame = new FunctionFrame(_target, function, allocation.Saved);
    }

    /// <summary>Writes each block a jump lands on, in order; each ends by falling through to the next one written.</summary>
    public void Emit() => _target.Writer.Function(_function.Symbol, () =>
    {
        _frame.Enter();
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
            block.Terminator.Accept(new TerminatorEmitter(_target, threads, _labels.Of, next, _frame));
        }
    });
}
