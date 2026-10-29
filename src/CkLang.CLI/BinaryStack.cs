using System.Buffers.Binary;
using System.Globalization;
using System.Text;
using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Ir;

namespace CkLang.CLI;

/// <summary>
/// The stack a built binary reserves, read from its own ELF symbol table and section headers, apart from the
/// compiler's account of it: the bytes of the region `ck_stack` declares, the section it lies in and whether that
/// section is zero-filled, taking no bytes of the file, and whether `ck_stack_top`, where the crt's `_start` sets %rsp,
/// lies just past the region on the alignment the target asks. `ckc binary` prints it as one line:
/// `stack     471 B   .bss, zero-filled, ck_stack_top at its end, aligned to 16`.
/// </summary>
public static class BinaryStack
{
    private const int SectionHeaderOffset = 0x28;
    private const int SectionHeaderCount = 0x3C;
    private const int SectionNamesIndex = 0x3E;
    private const int SectionHeaderBytes = 64;
    private const int SymbolBytes = 24;
    private const uint SymbolTable = 2;
    private const uint NoBits = 8;

    /// <summary>The line for the binary at <paramref name="path"/>.</summary>
    public static string Line(string path)
    {
        var image = File.ReadAllBytes(path);
        var sections = Sections(image);
        var symbols = sections.Where(section => section.Type == SymbolTable)
            .SelectMany(table => Symbols(image, table, sections[(int)table.Link]))
            .Where(symbol => symbol.Name is X86Names.StackSymbol or X86Names.StackTopSymbol)
            .ToDictionary(symbol => symbol.Name, symbol => symbol, StringComparer.Ordinal);
        if (!symbols.TryGetValue(X86Names.StackSymbol, out var stack) || !symbols.TryGetValue(X86Names.StackTopSymbol, out var top))
        {
            return $"stack     none: the binary defines no {X86Names.StackSymbol} and {X86Names.StackTopSymbol}";
        }

        var names = sections[BinaryPrimitives.ReadUInt16LittleEndian(image.AsSpan(SectionNamesIndex))];
        var section = sections[stack.Section];
        var filled = section.Type == NoBits ? "zero-filled" : "stored in the file";
        var end = top.Value == stack.Value + stack.Bytes ? "at its end" : $"{(long)(top.Value - stack.Value - stack.Bytes)} B past its end";
        var aligned = top.Value % IrTarget.StackAlignment == 0 ? $"aligned to {IrTarget.StackAlignment}" : $"not aligned to {IrTarget.StackAlignment}";
        return string.Create(CultureInfo.InvariantCulture,
            $"stack     {stack.Bytes} B   {Name(image, names, section.Name)}, {filled}, {X86Names.StackTopSymbol} {end}, {aligned}");
    }

    private sealed record Section(uint Name, uint Type, ulong Offset, ulong Bytes, uint Link);

    private sealed record Symbol(string Name, int Section, ulong Value, ulong Bytes);

    private static IReadOnlyList<Section> Sections(byte[] image)
    {
        var start = (int)BinaryPrimitives.ReadUInt64LittleEndian(image.AsSpan(SectionHeaderOffset));
        var count = BinaryPrimitives.ReadUInt16LittleEndian(image.AsSpan(SectionHeaderCount));
        return [.. Enumerable.Range(0, count).Select(index =>
        {
            var header = image.AsSpan(start + (index * SectionHeaderBytes), SectionHeaderBytes);
            return new Section(BinaryPrimitives.ReadUInt32LittleEndian(header), BinaryPrimitives.ReadUInt32LittleEndian(header[4..]),
                BinaryPrimitives.ReadUInt64LittleEndian(header[24..]), BinaryPrimitives.ReadUInt64LittleEndian(header[32..]),
                BinaryPrimitives.ReadUInt32LittleEndian(header[40..]));
        })];
    }

    private static IEnumerable<Symbol> Symbols(byte[] image, Section table, Section names)
    {
        for (var at = table.Offset; at + SymbolBytes <= table.Offset + table.Bytes; at += SymbolBytes)
        {
            var entry = image.AsSpan((int)at, SymbolBytes);
            yield return new Symbol(Name(image, names, BinaryPrimitives.ReadUInt32LittleEndian(entry)), BinaryPrimitives.ReadUInt16LittleEndian(entry[6..]),
                BinaryPrimitives.ReadUInt64LittleEndian(entry[8..]), BinaryPrimitives.ReadUInt64LittleEndian(entry[16..]));
        }
    }

    /// <summary>The name at <paramref name="offset"/> in the string table <paramref name="names"/>, up to its zero byte.</summary>
    private static string Name(byte[] image, Section names, uint offset)
    {
        var start = (int)(names.Offset + offset);
        var length = Array.IndexOf(image, (byte)0, start) - start;
        return Encoding.ASCII.GetString(image, start, length);
    }
}
