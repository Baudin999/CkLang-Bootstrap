using CkLang.Compiler.Emitters.X86;

namespace CkLang.CLI;

/// <summary>
/// The table a built binary carries in its section <see cref="X86Names.StatesSection"/>, which says where each state of
/// the program lies, read in the order <see cref="StateTable"/> prints it. Like <see cref="BinaryFrames"/> it is the
/// compiler's account of where to look, never of what to find: a compiler test says what each state holds, from the
/// language's rules.
/// </summary>
public static class BinaryStates
{
    /// <summary>
    /// One state: its name, the address of its static object and its bytes, and the byte runs, each its offset and
    /// its bytes, that the object holds before the run starts. A byte no run names the run has yet to write.
    /// </summary>
    public sealed record State(string Name, long Address, long Bytes, IReadOnlyList<(long Offset, long Bytes)> Written)
    {
        /// <summary>The byte runs of the object that no run of <see cref="Written"/> names, as offset and bytes.</summary>
        public IReadOnlyList<(long Offset, long Bytes)> Unwritten
        {
            get
            {
                var gaps = new List<(long Offset, long Bytes)>();
                var at = 0L;
                foreach (var (offset, bytes) in Written.OrderBy(run => run.Offset))
                {
                    if (offset > at)
                    {
                        gaps.Add((at, offset - at));
                    }

                    at = offset + bytes;
                }

                if (at < Bytes)
                {
                    gaps.Add((at, Bytes - at));
                }

                return gaps;
            }
        }
    }

    /// <summary>Every state of the binary's table, in the order of the program; empty when it carries none.</summary>
    public static IReadOnlyList<State> Read(ElfFile elf)
    {
        var table = new TableReader(elf.SectionBytes(X86Names.StatesSection) ?? []);
        var states = new List<State>();
        while (table.More)
        {
            var name = table.Text();
            var address = table.Quad();
            var bytes = table.Quad();
            var written = new List<(long Offset, long Bytes)>();
            for (var count = table.Quad(); count > 0; count--)
            {
                written.Add((table.Quad(), table.Quad()));
            }

            states.Add(new State(name, address, bytes, written));
        }

        return states;
    }
}
