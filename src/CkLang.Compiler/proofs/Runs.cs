using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// A function run on words known when compiling, step by step as the machine runs it: what a call whose every argument
/// is known answers, and every value one of its claims checks on the way. A run reads integer words alone, its
/// parameters, its locals and constants, and answers each leaf and each comparison as <see cref="KnownWords"/> does, the
/// owner the folding pass shares. A claim that fails, a leaf that raises and a raise end the run, as they end the
/// program's. A function that reads anything else, memory, a field or a float, that calls, or whose claim is answered
/// as a value, never runs; a run that reads a word no step wrote or passes <see cref="MostSteps"/> steps knows nothing:
/// the running program decides.
/// </summary>
public sealed class Runs
{
    /// <summary>The most blocks a run enters before it leaves its answer to the running program.</summary>
    public const int MostSteps = 1 << 20;

    private readonly MirFunction _function;
    private readonly TypeTable _types;
    private readonly HashSet<MirStatement> _watched = new(ReferenceEqualityComparer.Instance);
    private readonly List<Int128> _claimed = [];
    private bool _failed;

    private Runs(MirFunction function, TypeTable types, MirStatement? watched)
    {
        _function = function;
        _types = types;
        if (watched is not null)
        {
            _watched.Add(watched);
        }
    }

    /// <summary>How a run that knows its end ends: it returns <see cref="Value"/>, null for no word, or it raises.</summary>
    public sealed record Ending(Int128? Value, bool Raised);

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
    /// How <paramref name="function"/>, one <see cref="Runnable"/> admits over <paramref name="types"/>, ends on
    /// <paramref name="arguments"/>; null when the run knows nothing.
    /// </summary>
    public static Ending? Returned(MirFunction function, TypeTable types, IReadOnlyList<Int128> arguments) =>
        new Runs(function, types, null).Run(arguments);

    /// <summary>
    /// What <paramref name="check"/>, a claim of <paramref name="function"/>, one <see cref="Runnable"/> admits over
    /// <paramref name="types"/>, checks as the function runs on <paramref name="arguments"/>; null when the run knows
    /// nothing.
    /// </summary>
    public static Claim? Claimed(MirFunction function, TypeTable types, IReadOnlyList<Int128> arguments, MirStatement check)
    {
        var run = new Runs(function, types, check);
        if (run.Run(arguments) is null)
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

    private static Ending Raising => new(null, true);

    /// <summary>The run on <paramref name="arguments"/>: how it ends, or null when it knows nothing.</summary>
    private Ending? Run(IReadOnlyList<Int128> arguments)
    {
        if (_function.Parameters.Count != arguments.Count)
        {
            return null;
        }

        var words = new Dictionary<MirLocal, Int128>();
        for (var index = 0; index < arguments.Count; index++)
        {
            words[_function.Parameters[index]] = arguments[index];
        }

        var at = 0;
        for (var step = 0; step < MostSteps; step++)
        {
            var block = _function.Blocks[at];
            foreach (var statement in block.Statements)
            {
                var ran = Ran(statement, words);
                if (ran is Step.Unknown)
                {
                    return null;
                }

                if (ran is Step.Raised)
                {
                    return Raising;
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
                        return null;
                    }

                    at = holds ? branch.Then.Index : branch.Else.Index;
                    break;
                case MirReturn returned:
                    return Returning(returned, words);
                default:
                    return Raising;
            }
        }

        return null;
    }

    /// <summary>How one statement leaves the run: it goes on, it raises, or the run knows nothing.</summary>
    private enum Step
    {
        On,
        Raised,
        Unknown,
    }

    /// <summary>How <paramref name="returned"/> ends the run over <paramref name="words"/>; null when its word is not known.</summary>
    private static Ending? Returning(MirReturn returned, Dictionary<MirLocal, Int128> words)
    {
        if (returned.Value is null)
        {
            return new(null, false);
        }

        if (Word(returned.Value, words) is not { } value)
        {
            return null;
        }

        return new(value, false);
    }

    /// <summary>Runs <paramref name="statement"/> over <paramref name="words"/>.</summary>
    private Step Ran(MirStatement statement, Dictionary<MirLocal, Int128> words)
    {
        if (statement is MirCheckFits check)
        {
            if (Word(check.Value, words) is not { } value)
            {
                return Step.Unknown;
            }

            return Checked(statement, check.Fits, value);
        }

        var assign = (MirAssign)statement;
        if (assign.Value is MirUse use)
        {
            if (Word(use.Operand, words) is not { } used)
            {
                return Step.Unknown;
            }

            words[assign.Target] = used;
            return Step.On;
        }

        var leaf = (MirLeaf)assign.Value;
        if (Answer(leaf, words) is not { } answer)
        {
            return Step.Unknown;
        }

        if (answer.Raises)
        {
            return Step.Raised;
        }

        if (leaf.Fits is { } fits)
        {
            if (fits.Answers is not null || answer.Exact < Int128.MinValue || answer.Exact > Int128.MaxValue)
            {
                return Step.Unknown;
            }

            var claimed = Checked(statement, fits, (Int128)answer.Exact);
            if (claimed != Step.On)
            {
                return claimed;
            }
        }

        if (answer.Word is not { } word)
        {
            return leaf.Fits is null ? Step.Unknown : Step.Raised;
        }

        words[assign.Target] = word;
        return Step.On;
    }

    /// <summary>
    /// <paramref name="value"/> checked by <paramref name="statement"/> against <paramref name="fits"/>, kept when it is
    /// the claim watched: the run goes on when it holds, else it raises.
    /// </summary>
    private Step Checked(MirStatement statement, MirFits fits, Int128 value)
    {
        var watched = _watched.Contains(statement);
        if (watched)
        {
            _claimed.Add(value);
        }

        if (fits.Holds(value))
        {
            return Step.On;
        }

        _failed = watched;
        return Step.Raised;
    }

    /// <summary>What <paramref name="leaf"/> answers over <paramref name="words"/>; null when an operand is not known or it folds no answer.</summary>
    private static KnownWords.Answer? Answer(MirLeaf leaf, Dictionary<MirLocal, Int128> words)
    {
        var values = new List<Int128>();
        foreach (var argument in leaf.Arguments)
        {
            if (Word(argument, words) is not { } value)
            {
                return null;
            }

            values.Add(value);
        }

        return KnownWords.Of(leaf, values);
    }

    /// <summary>Whether the comparison <paramref name="test"/> holds over <paramref name="words"/>; null when an operand is not known.</summary>
    private bool? Holds(MirCompare test, Dictionary<MirLocal, Int128> words)
    {
        if (Word(test.Left, words) is not { } left)
        {
            return null;
        }

        if (Word(test.Right, words) is not { } right)
        {
            return null;
        }

        return KnownWords.Holds(test, left, right, _types[Type(test.Left)]);
    }

    /// <summary>The type of <paramref name="operand"/>, a constant's own or the type of the local it reads.</summary>
    private TypeId Type(MirOperand operand)
    {
        if (operand is MirConstant constant)
        {
            return constant.Type;
        }

        return _function.Locals[((MirRead)operand).Local.Index].Type;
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
