using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one owner of the entry point: `fn main` in `mod Main`. It finds the function in a program's HIR and holds its
/// result to an `Int`, the exit code `_start` hands to exit_group. It sits in the checker because the result type is a
/// checked type.
/// </summary>
public static class EntryPoint
{
    public const string Module = "Main";

    public const string Function = "main";

    private const string IntName = IntegerType.IntName;

    /// <summary>The `fn main` of `mod Main` among the program's files, or null when no file declares it. A test named `main` is no entry.</summary>
    public static HirFn? Find(HirProgram hir)
    {
        foreach (var file in hir.Sources)
        {
            if (file.Module.Name.Text != Module)
            {
                continue;
            }

            foreach (var fn in file.Items.OfType<HirFn>())
            {
                if (fn.Name.Text == Function && !fn.Test)
                {
                    return fn;
                }
            }
        }

        return null;
    }

    /// <summary>
    /// `main` returns the program's exit code, an `Int`; any other result type is refused at the type its signature
    /// writes.
    /// </summary>
    public static void RequireExitCode(CheckedProgram program, ErrorSink sink, HirFn main)
    {
        var result = program.Read(main.Signature.Result);
        if (result.Refused())
        {
            return;
        }

        if (result.Equals(program.Int))
        {
            return;
        }

        throw Refuse.At(sink, main.Signature.Returns.Span, $"`{main.Name.Text}` returns `{result}`, not `{IntName}`",
            $"`{main.Name.Text}` returns the program's exit code as an `{IntName}`: declare it `-> {IntName}`.", ErrorCodes.EntryNotInt);
    }
}
