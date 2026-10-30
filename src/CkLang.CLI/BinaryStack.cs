using System.Buffers.Binary;
using System.Globalization;
using System.Text;
using CkLang.Compiler.Emitters.X86;

namespace CkLang.CLI;

/// <summary>
/// The stack a built binary asks for, read from its own ELF symbol table, apart from the compiler's account of it: the
/// value of `ck_stack_bytes`, the bytes the crt's `_start` maps and commits before it calls `ck_entry`, and whether the
/// symbol is absolute, a number rather than an address. `ckc binary` prints it as one line:
/// `stack     471 B   ck_stack_bytes, absolute`.
/// </summary>
public static class BinaryStack
{
    private const int SectionHeaderOffset = 0x28;
    private const int SectionHeaderCount = 0x3C;
    private const int SectionHeaderBytes = 64;
    private const int SymbolBytes = 24;
    private const uint SymbolTable = 2;
    private const int Absolute = 0xFFF1;

    /// <summary>The line for the binary at <paramref name="path"/>.</summary>
    public static string Line(string path)
    {
        var image = File.ReadAllBytes(path);
        var sections = Sections(image);
        if (sections.Where(section => section.Type == SymbolTable)
                .SelectMany(table => Symbols(image, table, sections[(int)table.Link]))
                .FirstOrDefault(symbol => symbol.Name == X86Names.StackBytesSymbol) is not { } bytes)
        {
            return $"stack     none: the binary defines no {X86Names.StackBytesSymbol}";
        }

        var kind = bytes.Section == Absolute ? "absolute" : "not absolute";
        return string.Create(CultureInfo.InvariantCulture, $"stack     {bytes.Value} B   {X86Names.StackBytesSymbol}, {kind}");
    }

    private sealed record Section(uint Type, ulong Offset, ulong Bytes, uint Link);

    private sealed record Symbol(string Name, int Section, ulong Value);

    private static IReadOnlyList<Section> Sections(byte[] image)
    {
        var start = (int)BinaryPrimitives.ReadUInt64LittleEndian(image.AsSpan(SectionHeaderOffset));
        var count = BinaryPrimitives.ReadUInt16LittleEndian(image.AsSpan(SectionHeaderCount));
        return [.. Enumerable.Range(0, count).Select(index =>
        {
            var header = image.AsSpan(start + (index * SectionHeaderBytes), SectionHeaderBytes);
            return new Section(BinaryPrimitives.ReadUInt32LittleEndian(header[4..]),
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
                BinaryPrimitives.ReadUInt64LittleEndian(entry[8..]));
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
