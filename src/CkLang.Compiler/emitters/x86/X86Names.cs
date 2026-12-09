namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The names the emitter prints beside the mnemonics and registers of its tables, in AT&amp;T syntax for GNU `as`: the
/// instruction pointer, the directives, and the symbols the crt and the inspector read.
/// </summary>
public static class X86Names
{
    /// <summary>The base the read-only data an instruction reads is addressed from: the instruction pointer.</summary>
    public const string Rip = "%rip";

    public const string Text = ".text";
    public const string ReadOnlyData = ".section .rodata";

    /// <summary>The section of the static objects a run writes, each a state.</summary>
    public const string WritableData = ".data";
    public const string Balign = ".balign";
    public const string QuadData = ".quad";
    public const string LongData = ".long";
    public const string ShortData = ".short";
    public const string ByteData = ".byte";
    public const string ZeroData = ".zero";
    public const string Asciz = ".asciz";
    public const string SectionDirective = ".section";

    /// <summary>The flags of a section the loader never maps, which the program cannot read.</summary>
    public const string NotAllocated = "\"\"";
    public const string Progbits = "@progbits";
    public const string SetSymbol = ".set";
    public const string Globl = ".globl";
    public const string NonExecutableStack = ".section .note.GNU-stack,\"\",@progbits";

    /// <summary>
    /// A function's symbol, which spells its instance's types and the functions passed to it, as the assembler reads it:
    /// in quotes, so it may hold `&lt;`, `,` and a space.
    /// </summary>
    public static string Quoted(string symbol) => $"\"{symbol}\"";

    /// <summary>
    /// The absolute symbol whose value is the bytes of the program's own stack, as the LIR program's stack says: the crt's
    /// `_start` maps and commits that stack and sets %rsp to its top before it calls `ck_entry`.
    /// </summary>
    public const string StackBytesSymbol = "ck_stack_bytes";

    /// <summary>The section that holds the <see cref="FrameTable"/>, which the program never maps and the inspector reads.</summary>
    public const string FramesSection = ".ck_frames";

    /// <summary>The section that holds the <see cref="StateTable"/>, which the program never maps and the inspector reads.</summary>
    public const string StatesSection = ".ck_states";
}
