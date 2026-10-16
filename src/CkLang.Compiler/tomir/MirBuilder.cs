using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the MIR of a checked program from its HIR alone: the entry function, and every function a call in a function
/// it builds reaches, each once. A function instance is keyed by its declaration alone, as no function with type
/// parameters lowers yet; it takes the next function id when a call first reaches it.
/// </summary>
public sealed class MirBuilder
{
    private readonly Dictionary<HirFn, MirFunctionId> _ids = new(ReferenceEqualityComparer.Instance);
    private readonly Queue<HirFn> _pending = new();

    private MirBuilder()
    {
    }

    public static MirProgram Build(CheckedProgram program, Layouts layouts, HirFn entry)
    {
        var names = new FunctionNames(program.Hir);
        var builder = new MirBuilder();
        var start = builder.Of(entry);
        var functions = new List<MirFunction>();
        while (builder._pending.TryDequeue(out var function))
        {
            functions.Add(FunctionTranslation.Translate(names.Of(function), function, program, layouts, builder.Of));
        }

        return new MirProgram(functions, start);
    }

    /// <summary>The id of <paramref name="function"/>, the next one when this is the first time a call reaches it.</summary>
    private MirFunctionId Of(HirFn function)
    {
        if (!_ids.TryGetValue(function, out var id))
        {
            id = new MirFunctionId(_ids.Count);
            _ids[function] = id;
            _pending.Enqueue(function);
        }

        return id;
    }
}
