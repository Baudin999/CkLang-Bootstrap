using System.Globalization;
using System.Text;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>Accumulates assembly text one line at a time.</summary>
public sealed class AsmWriter
{
    private const string OperandSeparator = ", ";
    private const char LineEnd = '\n';

    private readonly StringBuilder _text = new();
    private readonly Dictionary<string, Range> _extents = new(StringComparer.Ordinal);

    public static string Immediate(long value) => $"${Number(value)}";

    public static string Number(long value) => value.ToString(CultureInfo.InvariantCulture);

    /// <summary><paramref name="text"/> as an assembler string, its backslashes and quotes escaped.</summary>
    public static string Text(string text) => $"\"{text.Replace("\\", "\\\\", StringComparison.Ordinal).Replace("\"", "\\\"", StringComparison.Ordinal)}\"";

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

    /// <summary>Where <see cref="Function"/> wrote each function, by its symbol.</summary>
    public IReadOnlyDictionary<string, Range> Extents => _extents;

    /// <summary>The `.type` and `.size` pair around a function, so tools see its extent, which is kept in <see cref="Extents"/>.</summary>
    public void Function(string symbol, Action body)
    {
        var first = _text.Length;
        _text.Append($"\t.type {symbol}, @function").Append(LineEnd);
        Label(symbol);
        body();
        _text.Append($"\t.size {symbol}, .-{symbol}").Append(LineEnd);
        _extents[symbol] = first.._text.Length;
    }

    public override string ToString() => _text.ToString();
}
