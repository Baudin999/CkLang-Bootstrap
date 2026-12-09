using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// A function run on words known when compiling, step by step as the machine runs it: what a call whose every argument
/// is known answers, and every value one of its claims checks on the way. A run reads integer words alone, its
/// parameters, its locals and constants, and runs each leaf as <see cref="FloorOperations.Fold"/> answers it. A claim
/// that fails, a leaf that raises and a raise end the run, as they end the program's. A function that reads anything
/// else, memory, a field or a float, that calls, or whose claim is answered as a value, never runs; a run that reads a
/// word no step wrote or passes <see cref="MostSteps"/> steps knows nothing: the running program decides.
/// </summary>
public sealed class Runs
{
    /// <summary>The most blocks a run enters before it leaves its answer to the running program.</summary>
    public const int MostSteps = 1 << 20;

    private readonly HashSet<MirStatement> _watched = new(ReferenceEqualityComparer.Instance);
    private readonly List<Int128> _claimed = [];
    private bool _failed;

    private Runs(MirStatement? watched)
    {
        if (watched is not null)
        {
            _watched.Add(watched);
        }
    }

    /// <summary>How a run ends: it returns <see cref="Value"/>, null for no word, or it raises, or it knows nothing.</summary>
    private sealed record Ending(Int128? Value, bool Raised, bool Known);

    /// <summary>
    /// Every value a claim checks as a function runs, in order; where <see cref="Fails"/>, the run raised at the claim,
    /// and the last of them is the value it failed on.
    /// </summary>
    public sealed record Claim(IReadOnlyList<Int128> Values, bool Fails);

    /// <summary>
    /// Whether <paramref name="function"/> is one a run may run: each of its locals is an integer or a Bool, by
    /// <paramref name="types"/>, every statement assigns a word a use or a leaf answers, or checks a word, and every
    /// terminator goes on, branches on a comparison, returns or raises.
    /// </summary>
    public static bool Runnable(MirFunction function, TypeTable types)
    {
        if (function.Locals.Any(local => types[local.Type] is not (ConcreteInteger or ConcreteBool)))
        {
            return false;
        }

        foreach (var block in function.Blocks)
        {
            foreach (var statement in block.Statements)
            {
                if (!Runnable(statement))
                {
                    return false;
                }
            }

            if (block.Terminator is not (MirGoto or MirBranch or MirReturn or MirRaise))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// The word <paramref name="function"/>, one <see cref="Runnable"/> admits, returns on <paramref name="arguments"/>:
    /// its value, an empty list when the run raises before it returns, or null when the run knows nothing.
    /// </summary>
    public static IReadOnlyList<Int128>? Returned(MirFunction function, IReadOnlyList<Int128> arguments)
    {
        var run = new Runs(null);
        var ending = run.Run(function, arguments);
        if (!ending.Known)
        {
            return null;
        }

        if (ending.Raised || ending.Value is not { } value)
        {
            return [];
        }

        return [value];
    }

    /// <summary>
    /// What <paramref name="check"/>, a claim of <paramref name="function"/>, one <see cref="Runnable"/> admits, checks
    /// as the function runs on <paramref name="arguments"/>; null when the run knows nothing.
    /// </summary>
    public static Claim? Claimed(MirFunction function, IReadOnlyList<Int128> arguments, MirStatement check)
    {
        var run = new Runs(check);
        var ending = run.Run(function, arguments);
        if (!ending.Known)
        {
            return null;
        }

        return new Claim(run._claimed, run._failed);
    }

    private static bool Runnable(MirStatement statement)
    {
        if (statement is MirCheckFits { Fits.Answers: null })
        {
            return true;
        }

        return statement is MirAssign { Value: MirUse or MirLeaf };
    }

    private static Ending Unknown => new(null, false, false);

    private static Ending Raising => new(null, true, true);

    private Ending Run(MirFunction function, IReadOnlyList<Int128> arguments)
    {
        if (function.Parameters.Count != arguments.Count)
        {
            return Unknown;
        }

        var words = new Dictionary<MirLocal, Int128>();
        for (var index = 0; index < arguments.Count; index++)
        {
            words[function.Parameters[index]] = arguments[index];
        }

        var at = 0;
        for (var step = 0; step < MostSteps; step++)
        {
            var block = function.Blocks[at];
            foreach (var statement in block.Statements)
            {
                var ran = Ran(statement, words);
                if (ran is not null)
                {
                    return ran;
                }
            }

            switch (block.Terminator)
            {
                case MirGoto jump:
                    at = jump.Target.Index;
                    break;
                case MirBranch branch:
                    if (Holds(branch.Test, words) is not { } holds)
                    {
                        return Unknown;
                    }

                    at = holds ? branch.Then.Index : branch.Else.Index;
                    break;
                case MirReturn returned:
                    if (returned.Value is null)
                    {
                        return new(null, false, true);
                    }

                    if (Word(returned.Value, words) is not { } value)
                    {
                        return Unknown;
                    }

                    return new(value, false, true);
                default:
                    return Raising;
            }
        }

        return Unknown;
    }

    /// <summary>Runs <paramref name="statement"/> over <paramref name="words"/>: null when the run goes on, else how it ends there.</summary>
    private Ending? Ran(MirStatement statement, Dictionary<MirLocal, Int128> words)
    {
        if (statement is MirCheckFits check)
        {
            if (Word(check.Value, words) is not { } value)
            {
                return Unknown;
            }

            return Checked(statement, check.Fits, value);
        }

        var assign = (MirAssign)statement;
        if (assign.Value is MirUse use)
        {
            if (Word(use.Operand, words) is not { } used)
            {
                return Unknown;
            }

            words[assign.Target] = used;
            return null;
        }

        var leaf = (MirLeaf)assign.Value;
        if (Answer(leaf, words) is not { } answer)
        {
            return Unknown;
        }

        if (answer.Raises)
        {
            return Raising;
        }

        if (leaf.Fits is { } fits)
        {
            if (fits.Answers is not null || answer.Value < Int128.MinValue || answer.Value > Int128.MaxValue)
            {
                return Unknown;
            }

            if (Checked(statement, fits, (Int128)answer.Value) is { } ended)
            {
                return ended;
            }
        }

        var word = answer.Value;
        if (leaf.Wraps)
        {
            word = FloorOperations.Wrap(leaf.At, word);
        }

        if (word < leaf.At.Min || word > leaf.At.Max)
        {
            return leaf.Fits is null ? Unknown : Raising;
        }

        words[assign.Target] = (Int128)word;
        return null;
    }

    /// <summary>
    /// <paramref name="value"/> checked by <paramref name="statement"/> against <paramref name="fits"/>, kept when it is
    /// the claim watched: null when it holds, else the raise that ends the run.
    /// </summary>
    private Ending? Checked(MirStatement statement, MirFits fits, Int128 value)
    {
        var watched = _watched.Contains(statement);
        if (watched)
        {
            _claimed.Add(value);
        }

        if (value >= fits.Min && value <= fits.Max && !(fits.NonZero && value == 0))
        {
            return null;
        }

        _failed = watched;
        return Raising;
    }

    /// <summary>The exact answer of <paramref name="leaf"/> over <paramref name="words"/>, or that it raises; null when an operand is not known or it folds no answer.</summary>
    private static (BigInteger Value, bool Raises)? Answer(MirLeaf leaf, Dictionary<MirLocal, Int128> words)
    {
        if (!FloorOperations.Folds(leaf.Operation))
        {
            return null;
        }

        var values = new List<Int128>();
        foreach (var argument in leaf.Arguments)
        {
            if (Word(argument, words) is not { } value)
            {
                return null;
            }

            values.Add(value);
        }

        if (values.Count != FloorOperations.Arity(leaf.Operation))
        {
            return null;
        }

        if (FloorOperations.Fold(leaf.Operation, leaf.At, values) is not { } answer)
        {
            return (BigInteger.Zero, true);
        }

        return (answer, false);
    }

    /// <summary>Whether the comparison <paramref name="test"/> holds over <paramref name="words"/>; null when an operand is not known.</summary>
    private static bool? Holds(MirCompare test, Dictionary<MirLocal, Int128> words)
    {
        if (Word(test.Left, words) is not { } left || Word(test.Right, words) is not { } right)
        {
            return null;
        }

        var answer = FloorOperations.Fold(test.Operation, IntegerFormat.Word(signed: true), [left, right]);
        if (answer is null)
        {
            return null;
        }

        return answer != 0;
    }

    /// <summary>The word <paramref name="operand"/> holds: a constant, or a local the run wrote; null for any other.</summary>
    private static Int128? Word(MirOperand operand, Dictionary<MirLocal, Int128> words)
    {
        if (operand is MirConstant constant)
        {
            return constant.Value;
        }

        if (operand is MirRead read && words.TryGetValue(read.Local, out var value))
        {
            return value;
        }

        return null;
    }
}
