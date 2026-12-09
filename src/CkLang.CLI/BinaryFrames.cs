using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// The table a built binary carries in its section <see cref="X86Names.FramesSection"/>, which says where the compiler
/// put each named local, read in the order <see cref="FrameTable"/> prints it. It is the compiler's account of where to
/// look, never of what to find: a compiler test says what each local holds, and where, from the language's rules.
/// </summary>
public static class BinaryFrames
{
    /// <summary>
    /// One function of the table: its label, the address of its entry code point and of each return's, the bytes from
    /// its frame's base, %rsp at a pause, to its incoming area, and each named local that lives in memory.
    /// </summary>
    public sealed record Function(string Label, long Entry, IReadOnlyList<long> Returns, long StackBytes, IReadOnlyList<Home> Homes)
    {
        /// <summary>The bytes from the frame's base a pause reads: past the incoming area's base and every home.</summary>
        public long Extent => Homes.Select(home => home.Offset + home.Bytes).Append(StackBytes).Max();
    }

    /// <summary>One named local: its source id in the compile that built the binary, its home's offset from the frame's base, its bytes, its type as written.</summary>
    public sealed record Home(SourceId Local, long Offset, long Bytes, string Type);

    /// <summary>Every function of the binary's table, in the order of the program; empty when it carries none.</summary>
    public static IReadOnlyList<Function> Read(ElfFile elf)
    {
        var table = new TableReader(elf.SectionBytes(X86Names.FramesSection) ?? []);
        var functions = new List<Function>();
        while (table.More)
        {
            var label = table.Text();
            var entry = table.Quad();
            var returns = Enumerable.Range(0, (int)table.Quad()).Select(_ => table.Quad()).ToList();
            var stack = table.Quad();
            var homes = Enumerable.Range(0, (int)table.Quad())
                .Select(_ => new Home(new SourceId((int)table.Quad()), table.Quad(), table.Quad(), table.Text())).ToList();
            functions.Add(new Function(label, entry, returns, stack, homes));
        }

        return functions;
    }
}
