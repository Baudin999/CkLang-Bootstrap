using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the MIR of a checked program from its HIR alone: the entry function, and every function instance a call in a
/// function it builds reaches, each once. An instance takes the next function id when a call first reaches it, and an
/// instance of a function with type parameters is named by the count of its declaration's instances before it.
/// </summary>
public sealed class MirBuilder
{
    private readonly Dictionary<FunctionInstance, MirFunctionId> _ids = [];
    private readonly Dictionary<HirFn, int> _instances = new(ReferenceEqualityComparer.Instance);
    private readonly Queue<(FunctionInstance Instance, MirFunctionName Name)> _pending = new();
    private readonly FunctionNames _names;

    private MirBuilder(FunctionNames names)
    {
        _names = names;
    }

    public static MirProgram Build(CheckedProgram program, Layouts layouts, HirFn entry)
    {
        var (built, start) = Translate(program, layouts, entry);
        return new MirProgram([.. built.Select(each => each.Function)], start);
    }

    /// <summary>The frame of every function <see cref="Build"/> builds, in the same order.</summary>
    public static IReadOnlyList<(MirFunctionName Name, FrameLayout Frame)> Frames(CheckedProgram program, Layouts layouts, HirFn entry) =>
        [.. Translate(program, layouts, entry).Built.Select(each => (each.Function.Name, each.Frame))];

    private static (List<(MirFunction Function, FrameLayout Frame)> Built, MirFunctionId Start) Translate(CheckedProgram program,
        Layouts layouts, HirFn entry)
    {
        var builder = new MirBuilder(new FunctionNames(program.Hir));
        var start = builder.Of(new FunctionInstance(entry, []));
        var built = new List<(MirFunction Function, FrameLayout Frame)>();
        while (builder._pending.TryDequeue(out var pending))
        {
            built.Add(FunctionTranslation.Translate(pending.Name, pending.Instance, program, layouts, builder.Of));
        }

        return (built, start);
    }

    /// <summary>The id of <paramref name="instance"/>, the next one when this is the first time a call reaches it.</summary>
    private MirFunctionId Of(FunctionInstance instance)
    {
        if (!_ids.TryGetValue(instance, out var id))
        {
            id = new MirFunctionId(_ids.Count);
            _ids[instance] = id;
            var name = _names.Of(instance.Function);
            if (instance.Types.Count > 0)
            {
                var count = _instances.GetValueOrDefault(instance.Function);
                _instances[instance.Function] = count + 1;
                name = name with { Instance = count };
            }

            _pending.Enqueue((instance, name));
        }

        return id;
    }
}
