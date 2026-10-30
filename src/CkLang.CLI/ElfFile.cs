using System.Buffers.Binary;
using System.Text;

namespace CkLang.CLI;

/// <summary>
/// A built binary as its ELF file says: whether its addresses are fixed at link time, each symbol of its own symbol
/// table, with the section it lies in and its value, and the bytes of a section by its name. An absolute symbol, a
/// number rather than an address, lies in <see cref="Absolute"/>.
/// </summary>
public sealed class ElfFile
{
    /// <summary>The section index of an absolute symbol, SHN_ABS.</summary>
    public const int Absolute = 0xFFF1;

    private const int TypeOffset = 0x10;
    private const int FixedExecutable = 2;
    private const int SectionHeaderOffset = 0x28;
    private const int SectionHeaderCount = 0x3C;
    private const int SectionNamesIndex = 0x3E;
    private const int SectionHeaderBytes = 64;
    private const int SymbolBytes = 24;
    private const uint SymbolTable = 2;

    private readonly byte[] _image;

    private ElfFile(byte[] image) => _image = image;

    public sealed record Symbol(string Name, int Section, ulong Value);

    /// <summary>The binary at <paramref name="path"/>.</summary>
    public static ElfFile Read(string path) => new(File.ReadAllBytes(path));

    /// <summary>
    /// Whether the binary is an `ET_EXEC` file, linked to fixed addresses and not position-independent: the kernel loads
    /// its code and data at the same addresses in every run.
    /// </summary>
    public bool FixedAddresses => BinaryPrimitives.ReadUInt16LittleEndian(_image.AsSpan(TypeOffset)) == FixedExecutable;

    /// <summary>The symbol named <paramref name="name"/>; null when the binary defines none.</summary>
    public Symbol? Find(string name)
    {
        var sections = Sections();
        return sections.Where(section => section.Type == SymbolTable)
            .SelectMany(table => Symbols(table, sections[(int)table.Link]))
            .FirstOrDefault(symbol => symbol.Name == name);
    }

    /// <summary>The bytes of the section named <paramref name="name"/> as the file holds them; null when the binary has none.</summary>
    public byte[]? SectionBytes(string name)
    {
        var sections = Sections();
        var names = sections[BinaryPrimitives.ReadUInt16LittleEndian(_image.AsSpan(SectionNamesIndex))];
        return sections.FirstOrDefault(section => Name(names, section.Name) == name) is { } found
            ? _image.AsSpan((int)found.Offset, (int)found.Bytes).ToArray()
            : null;
    }

    private sealed record Section(uint Name, uint Type, ulong Offset, ulong Bytes, uint Link);

    private IReadOnlyList<Section> Sections()
    {
        var start = (int)BinaryPrimitives.ReadUInt64LittleEndian(_image.AsSpan(SectionHeaderOffset));
        var count = BinaryPrimitives.ReadUInt16LittleEndian(_image.AsSpan(SectionHeaderCount));
        return [.. Enumerable.Range(0, count).Select(index =>
        {
            var header = _image.AsSpan(start + (index * SectionHeaderBytes), SectionHeaderBytes);
            return new Section(BinaryPrimitives.ReadUInt32LittleEndian(header), BinaryPrimitives.ReadUInt32LittleEndian(header[4..]),
                BinaryPrimitives.ReadUInt64LittleEndian(header[24..]), BinaryPrimitives.ReadUInt64LittleEndian(header[32..]),
                BinaryPrimitives.ReadUInt32LittleEndian(header[40..]));
        })];
    }

    private IEnumerable<Symbol> Symbols(Section table, Section names)
    {
        for (var at = table.Offset; at + SymbolBytes <= table.Offset + table.Bytes; at += SymbolBytes)
        {
            var entry = _image.AsSpan((int)at, SymbolBytes);
            yield return new Symbol(Name(names, BinaryPrimitives.ReadUInt32LittleEndian(entry)), BinaryPrimitives.ReadUInt16LittleEndian(entry[6..]),
                BinaryPrimitives.ReadUInt64LittleEndian(entry[8..]));
        }
    }

    /// <summary>The name at <paramref name="offset"/> in the string table <paramref name="names"/>, up to its zero byte.</summary>
    private string Name(Section names, uint offset)
    {
        var start = (int)(names.Offset + offset);
        var length = Array.IndexOf(_image, (byte)0, start) - start;
        return Encoding.ASCII.GetString(_image, start, length);
    }
}
