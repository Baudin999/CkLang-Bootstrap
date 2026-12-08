using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The MIR pass that folds what only the MIR knows: an integer or Bool local that one statement writes with a constant
/// and that is only ever read as a word is that constant at every read, a leaf over constants is its answer, a check of
/// a constant that holds its claim is gone, and a branch whose test compares two constants is a jump to the block it
/// takes. Blocks no jump reaches any longer and locals nothing names any longer leave the function. It is an
/// optimisation, so it runs on the proven program, after inlining, which makes constants of a callee's parameters: a
/// callee's `if` on a parameter its caller passes as a constant folds in the caller's copy. A leaf whose claim fails
/// over its constants, or that raises on them whatever its type, stays, and raises when it runs.
///
/// It decides no dead code. A branch the checker knows is dead, by a known value or by a test of a type parameter in an
/// instance, is no code in the language: its calls are no call sites, and it adds no effect, cycle, instance, stack or
/// refused raise. <c>KnownValues</c> owns that rule, and the lowering into MIR asks it and translates no dead branch, so
/// the MIR this pass reads holds none. The checker knows values only to decide which code is dead and to refuse what
/// raises whenever it runs; folding them is this pass's. A call in a branch the fold removes may leave its callee
/// reached by no root, and <see cref="ReachedFunctions"/> cuts it once the last optimisation ran.
/// </summary>
public static class Folding
{
    /// <summary><paramref name="program"/> with each function folded.</summary>
    public static MirProgram Run(MirProgram program) =>
        program with { Functions = [.. program.Functions.Select(function => Folded(function, program.Types))] };

    /// <summary>
    /// <paramref name="function"/> folded until nothing more folds: each round's constants, answers and jumps make the
    /// next round's, as a leaf over constants becomes a constant its own local then holds.
    /// </summary>
    private static MirFunction Folded(MirFunction function, TypeTable types)
    {
        var current = function;
        while (true)
        {
            var round = new Round(current, Constants(current, types), types);
            var blocks = current.Blocks.Select(round.Folded).ToList();
            if (!round.Changed)
            {
                return current;
            }

            current = Pruned(current with { Blocks = blocks });
        }
    }

    /// <summary>
    /// The value of each local of <paramref name="function"/> that is a constant at every read: an integer or a Bool
    /// that is no parameter, that one statement writes with a constant, and that every other place names it reads it
    /// as a word, so no place, address, call or other statement writes it.
    /// </summary>
    private static Dictionary<MirLocal, Int128> Constants(MirFunction function, TypeTable types)
    {
        var uses = LocalUses.Of(function);
        var constants = new Dictionary<MirLocal, Int128>();
        foreach (var block in function.Blocks)
        {
            foreach (var statement in block.Statements)
            {
                if (statement is not MirAssign { Value: MirUse { Operand: MirConstant constant } } assign)
                {
                    continue;
                }

                var local = assign.Target;
                if (function.Parameters.Contains(local))
                {
                    continue;
                }

                if (Format(types[function.Locals[local.Index].Type]) is null)
                {
                    continue;
                }

                if (uses.Count(local) != uses.Reads(local) + 1)
                {
                    continue;
                }

                constants[local] = constant.Value;
            }
        }

        return constants;
    }

    /// <summary>The integer format <paramref name="type"/> is held in: an integer's or a Bool's; null for any other type.</summary>
    private static IntegerFormat? Format(ConcreteType type)
    {
        if (type is ConcreteInteger integer)
        {
            return integer.Format;
        }

        if (type is ConcreteBool truth)
        {
            return truth.Format;
        }

        return null;
    }

    /// <summary>
    /// <paramref name="function"/> with only the blocks its entry reaches, as <see cref="ReachedBlocks"/> cuts them, and
    /// only the locals that are parameters or that a kept block names, as <see cref="KeptLocals"/> cuts them.
    /// </summary>
    private static MirFunction Pruned(MirFunction function)
    {
        var reached = ReachedBlocks.Of(function);
        var uses = LocalUses.Of(reached);
        return KeptLocals.Of(reached, local => uses.Count(local) > 0 || reached.Parameters.Contains(local));
    }

    /// <summary>
    /// One round of folding over a function, with <paramref name="constants"/>, its locals that are constants at every
    /// read: each read of one is its constant, and the statement that writes it is gone.
    /// </summary>
    private sealed class Round(MirFunction function, IReadOnlyDictionary<MirLocal, Int128> constants, TypeTable types) : MirRewriter
    {
        /// <summary>Whether the round folded anything.</summary>
        public bool Changed { get; private set; }

        /// <summary>
        /// <paramref name="block"/> folded: without the writes of the constants, each read of one its constant, each leaf
        /// over constants its answer, each check of a constant that holds gone, and a branch on two constants a jump.
        /// </summary>
        public MirBlock Folded(MirBlock block)
        {
            var statements = new List<MirStatement>();
            foreach (var statement in block.Statements)
            {
                if (statement is MirAssign assign && constants.ContainsKey(assign.Target))
                {
                    Changed = true;
                    continue;
                }

                var rewritten = Statement(statement);
                if (rewritten is MirCheckFits { Value: MirConstant value } check && Holds(check.Fits, value.Value))
                {
                    Changed = true;
                    continue;
                }

                statements.Add(Answered(rewritten));
            }

            return block with { Statements = statements, Terminator = block.Terminator.Accept(this) };
        }

        protected override MirLocal Local(MirLocal local) => local;

        public override MirOperand VisitRead(MirRead read)
        {
            if (!constants.TryGetValue(read.Local, out var value))
            {
                return read;
            }

            Changed = true;
            return new MirConstant(value, function.Locals[read.Local.Index].Type);
        }

        /// <summary>A branch whose test compares two constants, as a jump to the block the test takes.</summary>
        public override MirTerminator VisitBranch(MirBranch branch)
        {
            var rewritten = (MirBranch)base.VisitBranch(branch);
            if (Taken(rewritten.Test) is not { } holds)
            {
                return rewritten;
            }

            Changed = true;
            var target = rewritten.Else;
            if (holds)
            {
                target = rewritten.Then;
            }

            return new MirGoto(target) { Source = branch.Source, Inlined = branch.Inlined };
        }

        /// <summary>
        /// <paramref name="statement"/>, or, when it writes a leaf over constants whose answer it knows, the write of
        /// that answer as a constant of the local's type.
        /// </summary>
        private MirStatement Answered(MirStatement statement)
        {
            if (statement is not MirAssign { Value: MirLeaf leaf } assign)
            {
                return statement;
            }

            if (Answer(leaf) is not { } answer)
            {
                return statement;
            }

            Changed = true;
            var constant = new MirConstant(answer, function.Locals[assign.Target.Index].Type);
            return assign with { Value = new MirUse(constant) };
        }

        /// <summary>
        /// Whether the test <paramref name="test"/> holds, when it compares two integer constants; null when the running
        /// program decides it.
        /// </summary>
        private bool? Taken(MirCompare test)
        {
            if (test is not { Left: MirConstant left, Right: MirConstant right })
            {
                return null;
            }

            if (!FloorOperations.Folds(test.Operation))
            {
                return null;
            }

            if (Format(types[left.Type]) is not { } format)
            {
                return null;
            }

            if (FloorOperations.Fold(test.Operation, format, [left.Value, right.Value]) is not { } truth)
            {
                return null;
            }

            return truth != ConcreteBool.False;
        }

        /// <summary>
        /// The answer of <paramref name="leaf"/>, when each of its operands is a constant and its fold answers one that
        /// holds its claim: cut back to its format when it wraps. Null when an operand is not known, for a float leaf, a
        /// rounding, and where it raises or its claim fails, which the leaf does when it runs.
        /// </summary>
        private static Int128? Answer(MirLeaf leaf)
        {
            if (!FloorOperations.Folds(leaf.Operation))
            {
                return null;
            }

            var values = new List<Int128>();
            foreach (var argument in leaf.Arguments)
            {
                if (argument is not MirConstant constant)
                {
                    return null;
                }

                values.Add(constant.Value);
            }

            if (FloorOperations.Fold(leaf.Operation, leaf.At, values) is not { } exact)
            {
                return null;
            }

            var answer = exact;
            if (leaf.Wraps)
            {
                answer = FloorOperations.Wrap(leaf.At, exact);
            }

            if (answer < leaf.At.Min || answer > leaf.At.Max)
            {
                return null;
            }

            var value = (Int128)answer;
            if (leaf.Fits is { } fits && !Holds(fits, value))
            {
                return null;
            }

            return value;
        }

        /// <summary>Whether <paramref name="value"/> holds the claim <paramref name="fits"/>: it lies between its bounds, and is not 0 where the claim says so.</summary>
        private static bool Holds(MirFits fits, Int128 value)
        {
            if (value < fits.Min || value > fits.Max)
            {
                return false;
            }

            return !fits.NonZero || value != 0;
        }
    }
}
