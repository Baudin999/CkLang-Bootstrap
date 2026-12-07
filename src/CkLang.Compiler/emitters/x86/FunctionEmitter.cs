using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Prints one IR function: its code, one line of assembly for each line LIR selected, then the bytes each of its raises
/// logs, as read-only data.
/// </summary>
public sealed class FunctionEmitter(AsmWriter writer, IrFunction function, FloatConstants constants)
{
    private readonly FunctionLabels _labels = new(function.Symbol);

    public void Emit()
    {
        var printer = new MachinePrinter(writer, _labels, constants);
        writer.Function(X86Names.Quoted(function.Symbol), () =>
        {
            foreach (var line in function.Code)
            {
                line.Accept(printer);
            }
        });
        Logs();
    }

    /// <summary>The bytes each raise of the function logs, at its label, in the read-only data.</summary>
    private void Logs()
    {
        var logs = function.Blocks.Select(block => block.Terminator).OfType<IrRaise>().Select(raise => raise.Log).OfType<IrLog>().ToList();
        if (logs.Count == 0)
        {
            return;
        }

        writer.Op(X86Names.ReadOnlyData);
        foreach (var log in logs)
        {
            writer.Label(_labels.Of(log.Label));
            writer.Op(X86Names.ByteData, [.. log.Bytes.Select(each => AsmWriter.Number(each))]);
        }

        writer.Op(X86Names.Text);
    }
}
