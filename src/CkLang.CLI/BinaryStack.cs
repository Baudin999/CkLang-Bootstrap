using System.Globalization;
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
    /// <summary>The line for the binary at <paramref name="path"/>.</summary>
    public static string Line(string path)
    {
        if (ElfFile.Read(path).Find(X86Names.StackBytesSymbol) is not { } bytes)
        {
            return $"stack     none: the binary defines no {X86Names.StackBytesSymbol}";
        }

        var kind = bytes.Section == ElfFile.Absolute ? "absolute" : "not absolute";
        return string.Create(CultureInfo.InvariantCulture, $"stack     {bytes.Value} B   {X86Names.StackBytesSymbol}, {kind}");
    }
}
