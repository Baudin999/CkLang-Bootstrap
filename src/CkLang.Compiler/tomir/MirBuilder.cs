using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the MIR of a checked program from its HIR alone: the entry function, and every function instance a call in a
/// function it builds reaches, each once. An instance takes the next function id when a call first reaches it, and is
/// built and named by what it is, its types free of the aliases that call wrote, as <see cref="FunctionNames"/> names it. Every type its functions name takes its id in one table, which the program owns.
/// </summary>
public sealed class MirBuilder
{
    private readonly Dictionary<FunctionInstance, MirFunctionId> _ids = [];
    private readonly Queue<(FunctionInstance Instance, MirFunctionName Name)> _pending = new();
    private readonly FunctionNames _names;

    private MirBuilder(FunctionNames names)
    {
        _names = names;
    }

    /// <summary>The program that starts at <paramref name="entry"/>, its types in a table of their own.</summary>
    public static MirProgram Build(CheckedProgram program, HirFn entry, ErrorSink sink) => Build(program, entry, new TypeTableBuilder(program.Records), sink);

    /// <summary>
    /// The program that starts at <paramref name="entry"/>, each type it names taking its id from <paramref name="types"/>.
    /// The first node that does not lower yet is refused into <paramref name="sink"/>, and stops the build with a
    /// <see cref="ReportedRefusal"/>, which the driver catches.
    /// </summary>
    public static MirProgram Build(CheckedProgram program, HirFn entry, TypeTableBuilder types, ErrorSink sink)
    {
        var builder = new MirBuilder(new FunctionNames(program.Hir, entry));
        var start = builder.Of(FunctionInstance.Of(entry));
        var built = new List<MirFunction>();
        while (builder._pending.TryDequeue(out var pending))
        {
            built.Add(FunctionTranslation.Translate(pending.Name, pending.Instance, program, types, builder.Of, sink));
        }

        return new MirProgram(built, start, types.Table);
    }

    /// <summary>The id of <paramref name="instance"/>, the next one when this is the first time a call reaches it.</summary>
    private MirFunctionId Of(FunctionInstance instance)
    {
        if (!_ids.TryGetValue(instance, out var id))
        {
            id = new MirFunctionId(_ids.Count);
            _ids[instance] = id;
            var identity = instance.Identity;
            _pending.Enqueue((identity, _names.Of(identity)));
        }

        return id;
    }
}
