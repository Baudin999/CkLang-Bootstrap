using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits one IR function. It has no stack frame: its slots lie in its region of the image, at the offsets the layout
/// layer gave them.
/// </summary>
public sealed class FunctionEmitter
{
    private readonly AsmWriter _writer;
    private readonly IrFunction _function;
    private readonly FunctionLabels _labels;
    private readonly InstructionEmitter _instructions;
    private readonly TerminatorEmitter _terminators;

    public FunctionEmitter(AsmWriter writer, IrFunction function, PlacedRegion region,
        IReadOnlyDictionary<string, PlacedRegion> regions)
    {
        _writer = writer;
        _function = function;
        _labels = new FunctionLabels(function.Symbol);
        var addresses = new Addresses(writer, region, regions);
        _instructions = new InstructionEmitter(writer, addresses, _labels.Fresh);
        _terminators = new TerminatorEmitter(writer, addresses, _labels.Of);
    }

    public void Emit() => _writer.Function(_function.Symbol, () =>
    {
        foreach (var block in _function.Blocks)
        {
            _writer.Label(_labels.Of(block.Label));
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(_instructions);
            }

            block.Terminator.Accept(_terminators);
        }
    });
}
