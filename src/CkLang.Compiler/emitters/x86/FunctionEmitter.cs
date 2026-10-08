using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits one IR function. It has no stack frame: its slots lie in the registers the allocation gives them, or in its
/// region of the image, at the offsets the layout layer gave them.
/// </summary>
public sealed class FunctionEmitter
{
    private readonly EmitTarget _target;
    private readonly IrFunction _function;
    private readonly FunctionLabels _labels;
    private readonly InstructionEmitter _instructions;
    private readonly TerminatorEmitter _terminators;

    public FunctionEmitter(AsmWriter writer, IrFunction function, Allocation allocation)
    {
        _function = function;
        _labels = new FunctionLabels(function.Symbol);
        _target = new EmitTarget(writer, allocation);
        _instructions = new InstructionEmitter(_target, _labels.Fresh);
        _terminators = new TerminatorEmitter(_target, _labels.Of);
    }

    public void Emit() => _target.Writer.Function(_function.Symbol, () =>
    {
        var blocks = _function.Blocks;
        for (var index = 0; index < blocks.Count; index++)
        {
            var block = blocks[index];
            _target.Writer.Label(_labels.Of(block.Label));
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(_instructions);
            }

            _terminators.Emit(block.Terminator, index + 1 < blocks.Count ? blocks[index + 1].Label : null);
        }
    });
}
