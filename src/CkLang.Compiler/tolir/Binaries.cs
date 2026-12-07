using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The program a binary holds: one root, of the program's functions those its run reaches, every function a call
/// reaches from the root, in the program's order, and of its static objects those the reached functions address. A call
/// into the crt, `ck_syscall`, reaches no function of the program. The program `main` starts at holds no test, which no
/// call reaches, and a test's holds no other test.
/// </summary>
public static class Binaries
{
    /// <summary>The program of <paramref name="program"/> whose one root is <paramref name="root"/>, one of its roots.</summary>
    public static IrProgram From(IrProgram program, IrRoot root)
    {
        var bySymbol = program.Functions.ToDictionary(function => function.Symbol, StringComparer.Ordinal);
        var reached = new HashSet<string>(StringComparer.Ordinal) { root.Symbol };
        var pending = new Stack<string>([root.Symbol]);
        while (pending.TryPop(out var symbol))
        {
            foreach (var call in bySymbol[symbol].Blocks.Select(block => block.Terminator).OfType<IrCall>())
            {
                if (call.Symbol == IrTarget.SyscallSymbol)
                {
                    continue;
                }

                if (reached.Add(call.Symbol))
                {
                    pending.Push(call.Symbol);
                }
            }
        }

        IReadOnlyList<IrFunction> functions = [.. program.Functions.Where(function => reached.Contains(function.Symbol))];
        var addressed = Addressed(functions);
        IReadOnlyList<IrStatic> statics = [.. program.Statics.Where(each => addressed.Contains(each.Symbol))];
        return new IrProgram(functions, [root], statics, program.Raises);
    }

    /// <summary>The symbol of each static object one of <paramref name="functions"/> takes the address of.</summary>
    private static HashSet<string> Addressed(IReadOnlyList<IrFunction> functions)
    {
        var addressed = new HashSet<string>(StringComparer.Ordinal);
        foreach (var block in functions.SelectMany(function => function.Blocks))
        {
            foreach (var address in block.Instructions.OfType<IrStaticAddress>())
            {
                addressed.Add(address.Symbol);
            }
        }

        return addressed;
    }
}
