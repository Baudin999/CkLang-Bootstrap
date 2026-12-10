using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The MIR pass that inlines calls: it replaces a call with a copy of its callee's body, so the callee's work runs in
/// the caller's frame. It is an optimisation, so it runs on the proven program: the proofs check the program as it is
/// written, with its calls, and the copy keeps each check as the proofs left it. A call is inlined when its callee is
/// called once in its caller's part of the program, or is a small leaf. The program has two parts: the functions main
/// reaches, the program main starts, and the functions only tests reach. A test is not part of the program main starts,
/// so no test changes how main's binary is compiled, and a test's own calls are counted apart from main's. A small leaf
/// is a callee that, as the program was built, makes no call and holds at most <see cref="Small"/> statements. A call
/// is never inlined when its callee is an instance of a root, which stays for its own run, as the instance of `main` a
/// test's run calls when it reaches a mock stays the function that run returns from; when it recurses, since a copy of
/// its body cannot end; or when it answers an operation of an effect, which the world answers whatever its provider's
/// body says. Nothing is inlined into a caller that recurses: each level of a recursion stacks its frame, so a copy in
/// it would grow every level by the callee's words. The copy takes a local of the caller for each of the callee's and a
/// block for each of its blocks: the call's block binds each parameter to its argument and goes to the copy's entry,
/// and each return of the copy writes the call's destination and goes to the call's return block. Each copied statement
/// and terminator keeps its own source id and adds the call's to the calls it was inlined through. Functions are
/// inlined in the order of the call graph's components, <see cref="Cycles.Of"/>, so a callee's body is copied with its
/// own calls already inlined. A function every call of which is inlined stays until <see cref="ReachedFunctions"/> cuts
/// the program to the functions its roots reach.
/// </summary>
public sealed class Inlining
{
    /// <summary>
    /// The most statements a leaf may hold and still be inlined at every call. A call costs its caller a move for each
    /// argument, the call and its return, the callee's entry and exit and the registers it saves, and a move of its
    /// answer: about eight instructions, which a body of eight statements, most of them one instruction each, does not
    /// pass. A copy that small makes the program no larger and its run shorter.
    /// </summary>
    public const int Small = 8;

    private readonly MirProgram _program;
    private readonly SortedSet<int> _reachedFromMain;
    private readonly int[] _mainSites;
    private readonly int[] _testSites;
    private readonly HashSet<SourceId> _rootDeclarations;
    private readonly HashSet<int> _recursive = [];
    private readonly MirFunction[] _inlined;

    private Inlining(MirProgram program)
    {
        _program = program;
        _reachedFromMain = ReachedFunctions.From(program, [program.Main]);
        _mainSites = new int[program.Functions.Count];
        _testSites = new int[program.Functions.Count];
        _rootDeclarations = [.. program.Roots.Select(root => program.Functions[root.Index].Source)];
        _inlined = [.. program.Functions];
        for (var index = 0; index < program.Functions.Count; index++)
        {
            var sites = Sites(index);
            foreach (var call in program.Functions[index].Calls)
            {
                sites[call.Callee.Index]++;
            }
        }
    }

    /// <summary><paramref name="program"/> with every call it may inline inlined, each function in its place.</summary>
    public static MirProgram Run(MirProgram program)
    {
        var inlining = new Inlining(program);
        var indices = Enumerable.Range(0, program.Functions.Count).ToList();
        var components = Cycles.Of(indices, index => program.Functions[index].Calls.Select(call => call.Callee.Index));
        foreach (var component in components)
        {
            inlining.Mark(component);
            foreach (var index in component)
            {
                inlining.Inline(index);
            }
        }

        return program with { Functions = inlining._inlined };
    }

    /// <summary>
    /// Marks each function of <paramref name="component"/>, the functions that reach one another, that recurses: every
    /// one of a cycle of two or more, one that calls itself, and one that counts the levels of a recursion, as a
    /// function whose self-calls run in place does.
    /// </summary>
    private void Mark(IReadOnlyList<int> component)
    {
        foreach (var index in component)
        {
            var function = _program.Functions[index];
            var cycle = component.Count > 1;
            var self = function.Calls.Any(call => call.Callee.Index == index);
            if (cycle || self || function.Recursion is not null)
            {
                _recursive.Add(index);
            }
        }
    }

    /// <summary>
    /// Inlines the calls of function <paramref name="index"/> that <see cref="Inlines"/> allows. Functions are inlined
    /// in the order of their components, callees first, so each callee is copied with its own calls already inlined: a
    /// callee in the caller's own component is recursive, and nothing is inlined into or from it.
    /// </summary>
    private void Inline(int index)
    {
        var function = _program.Functions[index];
        var locals = new List<MirLocalDeclaration>(function.Locals);
        var blocks = new List<MirBlock>(function.Blocks);
        for (var block = 0; block < function.Blocks.Count; block++)
        {
            if (blocks[block].Terminator is not MirCall call)
            {
                continue;
            }

            if (!Inlines(index, call))
            {
                continue;
            }

            var callee = _inlined[call.Callee.Index];
            blocks[block] = Copy.Into(blocks[block], call, callee, locals, blocks);
        }

        _inlined[index] = function with { Locals = locals, Blocks = blocks };
    }

    /// <summary>
    /// Whether <paramref name="call"/>, made by function <paramref name="caller"/>, runs a copy of its callee, with the
    /// callee's own calls inlined, in its place.
    /// </summary>
    private bool Inlines(int caller, MirCall call)
    {
        var index = call.Callee.Index;
        if (_recursive.Contains(caller))
        {
            return false;
        }

        if (call.Operation)
        {
            return false;
        }

        if (_rootDeclarations.Contains(_program.Functions[index].Source))
        {
            return false;
        }

        if (_recursive.Contains(index))
        {
            return false;
        }

        if (Sites(caller)[index] == 1)
        {
            return true;
        }

        return SmallLeaf(_program.Functions[index]);
    }

    /// <summary>
    /// The count of call sites of each function in the part of the program function <paramref name="caller"/> lies in:
    /// the program main starts when main reaches it, the functions only tests reach otherwise.
    /// </summary>
    private int[] Sites(int caller)
    {
        if (_reachedFromMain.Contains(caller))
        {
            return _mainSites;
        }

        return _testSites;
    }

    /// <summary>
    /// Whether <paramref name="function"/>, as the program was built, makes no call and holds at most
    /// <see cref="Small"/> statements: a function whose source makes a call is no leaf, though every call it makes is
    /// inlined.
    /// </summary>
    private static bool SmallLeaf(MirFunction function)
    {
        if (function.Calls.Any())
        {
            return false;
        }

        var statements = function.Blocks.Sum(block => block.Statements.Count);
        return statements <= Small;
    }

    /// <summary>
    /// A copy of a callee's body in its caller: each of the callee's locals and blocks moved past the caller's, and each
    /// return made a write of the call's destination and a jump to the call's return block.
    /// </summary>
    private sealed class Copy(MirCall call, int locals, int blocks) : MirRewriter
    {
        /// <summary>
        /// <paramref name="site"/>, the block that ends in <paramref name="call"/>, with <paramref name="callee"/>'s
        /// locals added to <paramref name="locals"/> and its copied blocks to <paramref name="blocks"/>: its statements,
        /// then each parameter bound to its argument, then a jump to the copy's entry.
        /// </summary>
        public static MirBlock Into(MirBlock site, MirCall call, MirFunction callee, List<MirLocalDeclaration> locals, List<MirBlock> blocks)
        {
            if (call.Arguments.Count != callee.Parameters.Count)
            {
                throw new InvalidOperationException($"compiler bug: a call of `{callee.Name.Label}` passes {call.Arguments.Count} words for its {callee.Parameters.Count} parameters");
            }

            var copy = new Copy(call, locals.Count, blocks.Count);
            locals.AddRange(callee.Locals);
            blocks.AddRange(callee.Blocks.Select(copy.Copied));
            var statements = new List<MirStatement>(site.Statements);
            for (var parameter = 0; parameter < call.Arguments.Count; parameter++)
            {
                var bound = new MirAssign(copy.Local(callee.Parameters[parameter]), new MirUse(call.Arguments[parameter]));
                statements.Add(bound with { Source = call.Source });
            }

            var entry = new MirGoto(copy.Target(new MirBlockId(0))) { Source = call.Source };
            return site with { Statements = statements, Terminator = entry };
        }

        protected override MirLocal Local(MirLocal local) => new(locals + local.Index);

        protected override MirBlockId Target(MirBlockId block) => new(blocks + block.Index);

        /// <summary>
        /// <paramref name="block"/> of the callee as its copy runs it: renamed, a return made a write of the word it
        /// returns into the call's destination, when it returns one, then a jump to the call's return block, and every
        /// statement and its terminator inlined through the call.
        /// </summary>
        private MirBlock Copied(MirBlock block)
        {
            var renamed = Block(block);
            var statements = renamed.Statements.Select(Through).ToList();
            if (block.Terminator is not MirReturn ret)
            {
                return renamed with { Statements = statements, Terminator = Through(renamed.Terminator) };
            }

            var back = new MirGoto(call.Return) { Source = ret.Source, Inlined = Through(ret.Inlined) };
            if (Answer(ret) is { } answer)
            {
                statements.Add(answer);
            }

            return renamed with { Statements = statements, Terminator = back };
        }

        private MirStatement Through(MirStatement statement) => statement with { Inlined = Through(statement.Inlined) };

        private MirTerminator Through(MirTerminator terminator) => terminator with { Inlined = Through(terminator.Inlined) };

        /// <summary><paramref name="inlined"/>, the calls a node was inlined through, and then this call, the outermost.</summary>
        private IReadOnlyList<SourceId> Through(IReadOnlyList<SourceId> inlined) => [.. inlined, call.Source];

        /// <summary>The write of the word <paramref name="ret"/> returns into the call's destination, or null when it returns none.</summary>
        private MirAssign? Answer(MirReturn ret)
        {
            if (ret.Value is null && call.Destination is null)
            {
                return null;
            }

            if (ret.Value is not { } value || call.Destination is not { } destination)
            {
                throw new InvalidOperationException("compiler bug: a call and the return of its callee disagree on whether a word is returned");
            }

            var answer = new MirAssign(destination, new MirUse(value.Accept(this)));
            return answer with { Source = ret.Source, Inlined = Through(ret.Inlined) };
        }
    }
}
