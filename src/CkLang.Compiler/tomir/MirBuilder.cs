using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the MIR of a checked program from its HIR alone: the entry function, and every function a call in a function
/// it builds reaches, each once.
/// </summary>
public static class MirBuilder
{
    public static MirProgram Build(CheckedProgram program, Layouts layouts, HirFn entry)
    {
        var symbols = new FunctionSymbols(program.Hir);
        var built = new HashSet<HirFn>(ReferenceEqualityComparer.Instance) { entry };
        var pending = new Queue<HirFn>([entry]);
        var functions = new List<MirFunction>();
        while (pending.TryDequeue(out var function))
        {
            functions.Add(FunctionTranslation.Translate(symbols.Of(function), function, program, layouts, callee =>
            {
                if (built.Add(callee))
                {
                    pending.Enqueue(callee);
                }

                return symbols.Of(callee);
            }));
        }

        return new MirProgram(functions, symbols.Of(entry));
    }
}
