namespace CkLang.Compiler.Emitters.X86;

/// <summary>The registers, mnemonics and directives the emitter writes, in AT&amp;T syntax for GNU `as`.</summary>
public static class X86Names
{
    public const string Rax = "%rax";
    public const string Al = "%al";
    public const string Rbp = "%rbp";
    public const string Rsp = "%rsp";
    public const string Edi = "%edi";
    public const string Esi = "%esi";

    public const string Mov = "mov";
    public const string Movabs = "movabs";
    public const string Movzbq = "movzbq";
    public const string Add = "add";
    public const string Sub = "sub";
    public const string Cmp = "cmp";
    public const string Cmpq = "cmpq";
    public const string Setl = "setl";
    public const string Jmp = "jmp";
    public const string Jne = "jne";
    public const string Jo = "jo";
    public const string Push = "push";
    public const string Call = "call";
    public const string Leave = "leave";
    public const string Ret = "ret";
    public const string Hlt = "hlt";

    public const string Text = ".text";
    public const string Globl = ".globl";
    public const string NonExecutableStack = ".section .note.GNU-stack,\"\",@progbits";

    /// <summary>The crt's entry hook: `_start` calls it and exits with what it returns in %rax.</summary>
    public const string EntrySymbol = "ck_entry";

    /// <summary>The crt's one syscall trampoline.</summary>
    public const string SyscallSymbol = "ck_syscall";

    public const int SlotBytes = 8;
    public const int StackAlignment = 16;
}
