using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the MIR of a checked program from its HIR alone: the entry function, and every function instance a call in a
/// function it builds reaches, each once. An instance takes the next function id when a call first reaches it. An
/// instance of a function with type parameters or a parameter of type `Fn` is named by the count of its declaration's
/// instances before it, and an instance of a lambda by the count of the instances of lambdas its function holds before it.
/// Every type its functions name takes its id in one table, which the program owns.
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

    /// <summary>The program that starts at <paramref name="entry"/>, its types in a table of their own.</summary>
    public static MirProgram Build(CheckedProgram program, HirFn entry, ErrorSink sink) => Build(program, entry, new TypeTableBuilder(program.Records), sink);

    /// <summary>
    /// The program that starts at <paramref name="entry"/>, each type it names taking its id from <paramref name="types"/>.
    /// The first node that does not lower yet is refused into <paramref name="sink"/>, and stops the build with a
    /// <see cref="ReportedRefusal"/>, which the driver catches.
    /// </summary>
    public static MirProgram Build(CheckedProgram program, HirFn entry, TypeTableBuilder types, ErrorSink sink)
    {
        var builder = new MirBuilder(new FunctionNames(program.Hir));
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
