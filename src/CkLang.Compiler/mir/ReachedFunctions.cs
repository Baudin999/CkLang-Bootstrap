namespace CkLang.Compiler.Mir;

/// <summary>
/// A program cut to the functions its roots reach through the calls it makes: the one owner of that cut, run once the
/// last optimisation that can drop a call ran, as inlining drops the call it copies and folding a call in a branch it
/// removes. The functions that stay keep their order, and each call and root names its callee's new place.
/// </summary>
public static class ReachedFunctions
{
    /// <summary><paramref name="program"/> with only the functions a root reaches, renumbered in their order.</summary>
    public static MirProgram Of(MirProgram program)
    {
        var roots = program.Roots.Select(root => root.Index).ToList();
        var reached = new SortedSet<int>(roots);
        var pending = new Stack<int>(roots);
        while (pending.TryPop(out var caller))
        {
            foreach (var call in program.Functions[caller].Calls)
            {
                if (reached.Add(call.Callee.Index))
                {
                    pending.Push(call.Callee.Index);
                }
            }
        }

        if (reached.Count == program.Functions.Count)
        {
            return program;
        }

        var places = new Dictionary<int, MirFunctionId>();
        foreach (var index in reached)
        {
            places[index] = new MirFunctionId(places.Count);
        }

        var functions = new List<MirFunction>();
        foreach (var index in reached)
        {
            var function = program.Functions[index];
            var blocks = function.Blocks.Select(block => Renumbered(block, places)).ToList();
            functions.Add(function with { Blocks = blocks });
        }

        var placed = program.Roots.Select(root => places[root.Index]).ToList();
        return program with { Functions = functions, Roots = placed };
    }

    /// <summary><paramref name="block"/> with the call it ends in, if any, naming its callee's place in <paramref name="places"/>.</summary>
    private static MirBlock Renumbered(MirBlock block, IReadOnlyDictionary<int, MirFunctionId> places)
    {
        if (block.Terminator is not MirCall call)
        {
            return block;
        }

        return block with { Terminator = call with { Callee = places[call.Callee.Index] } };
    }
}
