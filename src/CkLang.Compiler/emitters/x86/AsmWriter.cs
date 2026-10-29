using System.Globalization;
using System.Text;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>Accumulates assembly text one line at a time.</summary>
public sealed class AsmWriter
{
    private const string OperandSeparator = ", ";
    private const char LineEnd = '\n';

    private readonly StringBuilder _text = new();

    public static string Immediate(long value) => $"${Number(value)}";

    public static string Number(long value) => value.ToString(CultureInfo.InvariantCulture);

    /// <summary>The memory operand `offset(base)`.</summary>
    public static string Memory(int offset, string register) => $"{Number(offset)}({register})";

    /// <summary>The memory operand `offset(base,index,scale)`.</summary>
    public static string Indexed(int offset, string register, string index, int scale) =>
        $"{Number(offset)}({register},{index},{Number(scale)})";

    /// <summary>One instruction or directive with its operands.</summary>
    public void Op(string mnemonic, params string[] operands) =>
        _text.Append($"\t{mnemonic}").Append(operands.Length == 0 ? string.Empty : $" {string.Join(OperandSeparator, operands)}")
            .Append(LineEnd);

    public void Label(string name) => _text.Append($"{name}:").Append(LineEnd);

    /// <summary>The `.type` and `.size` pair around a function, so tools see its extent.</summary>
    public void Function(string symbol, Action body)
    {
        _text.Append($"\t.type {symbol}, @function").Append(LineEnd);
        Label(symbol);
        body();
        _text.Append($"\t.size {symbol}, .-{symbol}").Append(LineEnd);
    }

    /// <summary>The `.type` and `.size` pair of a region of <paramref name="bytes"/> zero bytes, so tools see its extent, its label, then the bytes.</summary>
    public void Region(string symbol, long bytes)
    {
        _text.Append($"\t.type {symbol}, @object").Append(LineEnd);
        _text.Append($"\t.size {symbol}, {Number(bytes)}").Append(LineEnd);
        Label(symbol);
        Op(X86Names.Skip, Number(bytes));
    }

    public override string ToString() => _text.ToString();
}
