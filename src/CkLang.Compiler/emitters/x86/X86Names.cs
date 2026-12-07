using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>The registers, mnemonics and directives the emitter writes, in AT&amp;T syntax for GNU `as`.</summary>
public static class X86Names
{
    public const string Rax = "%rax";
    public const string Eax = "%eax";
    public const string Ax = "%ax";
    public const string Al = "%al";
    public const string Rcx = "%rcx";
    public const string Ecx = "%ecx";
    public const string Cx = "%cx";
    public const string Cl = "%cl";
    public const string Rdx = "%rdx";
    public const string Rsi = "%rsi";
    public const string Rdi = "%rdi";
    public const string Rbx = "%rbx";
    public const string Ebx = "%ebx";
    public const string Bx = "%bx";
    public const string Bl = "%bl";
    public const string Rbp = "%rbp";
    public const string Ebp = "%ebp";
    public const string Bp = "%bp";
    public const string Bpl = "%bpl";
    public const string R8 = "%r8";
    public const string R9 = "%r9";
    public const string R12 = "%r12";
    public const string R13 = "%r13";
    public const string R14 = "%r14";
    public const string R15 = "%r15";
    public const string Rsp = "%rsp";
    public const string Edi = "%edi";
    public const string Esi = "%esi";

    /// <summary>The suffixes that name the low 32, 16 and 8 bits of %r8 to %r15.</summary>
    public const string LongSuffix = "d";

    public const string WordSuffix = "w";

    public const string ByteSuffix = "b";

    public const string Mov = "mov";
    public const string Movq = "movq";
    public const string Movabs = "movabs";
    public const string Movl = "movl";
    public const string Movw = "movw";
    public const string Movb = "movb";
    public const string Movslq = "movslq";
    public const string Movswq = "movswq";
    public const string Movzwq = "movzwq";
    public const string Movsbq = "movsbq";
    public const string Movzbq = "movzbq";
    public const string Lea = "lea";

    /// <summary>The string moves, which copy from (%rsi) to (%rdi) and step both past what they copied, by width.</summary>
    public const string Movsq = "movsq";
    public const string Movsl = "movsl";
    public const string Movsw = "movsw";
    public const string Movsb = "movsb";

    /// <summary>The string stores, which write %rax's low bytes to (%rdi) and step it past what they wrote, by width.</summary>
    public const string Stosq = "stosq";
    public const string Stosl = "stosl";
    public const string Stosw = "stosw";
    public const string Stosb = "stosb";

    /// <summary>Repeats the string move or store after it %rcx times.</summary>
    public const string Rep = "rep";
    public const string Add = "add";
    public const string And = "and";
    public const string Or = "or";
    public const string Andb = "andb";
    public const string Orb = "orb";
    public const string Xor = "xor";
    public const string Imul = "imul";
    public const string Mul = "mul";
    public const string Idiv = "idiv";
    public const string Div = "div";
    public const string Cqo = "cqo";
    public const string Neg = "neg";
    public const string Not = "not";
    public const string Tzcnt = "tzcnt";
    public const string Shl = "shl";
    public const string Sar = "sar";
    public const string Shr = "shr";
    public const string Test = "test";
    public const string Cmp = "cmp";
    public const string Cmpq = "cmpq";
    public const string Set = "set";
    public const string Jmp = "jmp";
    public const string Jump = "j";
    public const string Je = "je";
    public const string Jne = "jne";
    public const string Jo = "jo";
    public const string Jc = "jc";
    public const string Jl = "jl";
    public const string Jg = "jg";
    public const string Jae = "jae";
    public const string Jb = "jb";
    public const string Ja = "ja";
    public const string Sub = "sub";
    public const string Call = "call";
    public const string Push = "push";
    public const string Pop = "pop";
    public const string Ret = "ret";
    public const string Hlt = "hlt";

    // The SSE instructions over a binary32, each the one LIR names; `roundss` is SSE4.1's.
    public const string Movss = "movss";
    public const string Addss = "addss";
    public const string Subss = "subss";
    public const string Mulss = "mulss";
    public const string Divss = "divss";
    public const string Cmpeqss = "cmpeqss";
    public const string Cmpneqss = "cmpneqss";
    public const string Cmpltss = "cmpltss";
    public const string Cmpless = "cmpless";
    public const string Xorps = "xorps";
    public const string Cvtsi2ssq = "cvtsi2ssq";
    public const string Movd = "movd";
    public const string Sqrtss = "sqrtss";
    public const string Roundss = "roundss";
    public const string Ucomiss = "ucomiss";
    public const string Cvttss2si = "cvttss2si";

    // The SSE2 instructions over a binary64, each the one LIR names, and the one widening a binary32 into one; `roundsd`
    // is SSE4.1's.
    public const string Movsd = "movsd";
    public const string Addsd = "addsd";
    public const string Subsd = "subsd";
    public const string Mulsd = "mulsd";
    public const string Divsd = "divsd";
    public const string Cmpeqsd = "cmpeqsd";
    public const string Cmpneqsd = "cmpneqsd";
    public const string Cmpltsd = "cmpltsd";
    public const string Cmplesd = "cmplesd";
    public const string Xorpd = "xorpd";
    public const string Cvtsi2sdq = "cvtsi2sdq";
    public const string Sqrtsd = "sqrtsd";
    public const string Roundsd = "roundsd";
    public const string Ucomisd = "ucomisd";
    public const string Cvttsd2si = "cvttsd2si";
    public const string Cvtss2sd = "cvtss2sd";

    /// <summary>The prefix of a float register's name, as `%xmm8`.</summary>
    public const string FloatRegister = "%xmm";

    /// <summary>The register a float a call returns travels in, `%xmm0`.</summary>
    public const string FloatResult = FloatRegister + "0";

    /// <summary>The base a constant is addressed from: the instruction pointer, as `.Lck_float_3ff0000000000000(%rip)`.</summary>
    public const string Rip = "%rip";

    public const string Text = ".text";
    public const string ReadOnlyData = ".section .rodata";

    /// <summary>The section of the static objects a run writes, the state of a mock.</summary>
    public const string WritableData = ".data";
    public const string Balign = ".balign";
    public const string QuadData = ".quad";
    public const string LongData = ".long";
    public const string ShortData = ".short";
    public const string ByteData = ".byte";
    public const string ZeroData = ".zero";
    public const string SetSymbol = ".set";
    public const string Globl = ".globl";
    public const string NonExecutableStack = ".section .note.GNU-stack,\"\",@progbits";

    /// <summary>
    /// A function's symbol, which spells its instance's types and the functions passed to it, as the assembler reads it:
    /// in quotes, so it may hold `&lt;`, `,` and a space.
    /// </summary>
    public static string Quoted(string symbol) => $"\"{symbol}\"";

    /// <summary>The crt's entry hook: `_start` calls it and exits with what it returns in %rax.</summary>
    public const string EntrySymbol = IrTarget.EntrySymbol;

    /// <summary>The crt's one syscall trampoline.</summary>
    public const string SyscallSymbol = IrTarget.SyscallSymbol;

    /// <summary>The number of Linux's write, which `ck_syscall` makes with its first argument.</summary>
    public const int WriteCall = IrTarget.WriteCall;

    /// <summary>The file descriptor of stderr, which a raise's log is written to.</summary>
    public const int StandardError = IrTarget.StandardError;

    /// <summary>
    /// The absolute symbol whose value is the bytes of the program's own stack, as the LIR program's stack says: the crt's
    /// `_start` maps and commits that stack and sets %rsp to its top before it calls `ck_entry`.
    /// </summary>
    public const string StackBytesSymbol = "ck_stack_bytes";

    /// <summary>The section that holds the <see cref="FrameTable"/>, which the program never maps and the inspector reads.</summary>
    public const string FramesSection = ".ck_frames";

    /// <summary>`and` with this rounds %rsp down to the alignment a call into the crt expects.</summary>
    public const int StackAlignmentMask = -IrTarget.StackAlignment;
}
