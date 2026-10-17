using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the MIR of a checked program from its HIR alone: the entry function, and every function instance a call in a
/// function it builds reaches, each once. An instance takes the next function id when a call first reaches it. An
/// instance of a function with type parameters or a parameter of type `Fn` is named by the count of its declaration's
/// instances before it, and an instance of a lambda by the count of the instances of lambdas its function holds before it.
/// </summary>
public sealed class MirBuilder
{
    private readonly Dictionary<FunctionInstance, MirFunctionId> _ids = [];
    private readonly Dictionary<HirFn, int> _instances = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirFn, int> _lambdas = new(ReferenceEqualityComparer.Instance);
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
        var start = builder.Of(FunctionInstance.Of(entry));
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
            if (instance.Lambda is not null)
            {
                name = name with { Lambda = Count(_lambdas, instance.Function) };
            }
            else if (instance.Types.Count > 0 || instance.Passed.Count > 0)
            {
                name = name with { Instance = Count(_instances, instance.Function) };
            }

            _pending.Enqueue((instance, name));
        }

        return id;
    }

    /// <summary>How many instances <paramref name="counted"/> counted for <paramref name="function"/> before this one, which it counts.</summary>
    private static int Count(Dictionary<HirFn, int> counted, HirFn function)
    {
        var count = counted.GetValueOrDefault(function);
        counted[function] = count + 1;
        return count;
    }
}
