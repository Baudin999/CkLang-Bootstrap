using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits one IR function: its <see cref="FunctionFrame"/>'s entry, then its blocks, then the bytes each of its raises
/// logs, as read-only data. Its slots lie in the registers the lowering into LIR gave them, or in the frame, at the
/// offsets the layout layer gave them.
/// </summary>
public sealed class FunctionEmitter
{
    private readonly EmitTarget _target;
    private readonly IrFunction _function;
    private readonly FunctionLabels _labels;
    private readonly InstructionEmitter _instructions;
    private readonly FunctionFrame _frame;

    public FunctionEmitter(AsmWriter writer, IrFunction function, FloatConstants constants)
    {
        _function = function;
        _labels = new FunctionLabels(function.Symbol);
        _target = new EmitTarget(writer, function, constants);
        _instructions = new InstructionEmitter(_target, _labels);
        _frame = new FunctionFrame(_target, function, _labels);
    }

    /// <summary>Writes each block in order, each ending by falling through to the next one when it goes on there, then the bytes of each log.</summary>
    public void Emit()
    {
        Code();
        Logs();
    }

    private void Code() => _target.Writer.Function(X86Names.Quoted(_function.Symbol), () =>
    {
        _frame.Enter();
        var blocks = _function.Blocks;
        for (var index = 0; index < blocks.Count; index++)
        {
            var block = blocks[index];
            _target.Writer.Label(_labels.Of(block.Label));
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(_instructions);
            }

            IrLabel? next = index + 1 < blocks.Count ? blocks[index + 1].Label : null;
            block.Terminator.Accept(new TerminatorEmitter(_target, _labels, next, _frame));
        }
    });

    /// <summary>The bytes each raise of the function logs, at its label, in the read-only data.</summary>
    private void Logs()
    {
        var logs = _function.Blocks.Select(block => block.Terminator).OfType<IrRaise>().Select(raise => raise.Log).OfType<IrLog>().ToList();
        if (logs.Count == 0)
        {
            return;
        }

        var writer = _target.Writer;
        writer.Op(X86Names.ReadOnlyData);
        foreach (var log in logs)
        {
            writer.Label(_labels.Of(log.Label));
            writer.Op(X86Names.ByteData, [.. log.Bytes.Select(each => AsmWriter.Number(each))]);
        }

        writer.Op(X86Names.Text);
    }
}
