using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;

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

    public FunctionEmitter(AsmWriter writer, IrFunction function, IReadOnlyDictionary<string, PlacedRegion> regions,
        Allocation allocation)
    {
        _function = function;
        _labels = new FunctionLabels(function.Symbol);
        _target = new EmitTarget(writer, regions, allocation);
        _instructions = new InstructionEmitter(_target, _labels.Fresh);
        _terminators = new TerminatorEmitter(_target, _labels.Of);
    }

    public void Emit() => _target.Writer.Function(_function.Symbol, () =>
    {
        foreach (var block in _function.Blocks)
        {
            _target.Writer.Label(_labels.Of(block.Label));
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(_instructions);
            }

            block.Terminator.Accept(_terminators);
        }
    });
}
