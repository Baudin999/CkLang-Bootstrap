using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// A function run on words known when compiling, step by step as the machine runs it: what a call whose every argument
/// is known answers, and every value one of its claims checks on the way. A run reads integer words alone, its
/// parameters, its locals and constants, and answers each leaf and each comparison as <see cref="KnownWords"/> does, the
/// owner the folding pass shares. A function whose result is stored in bytes writes it through the address its caller
/// passes first, which a run holds as the words it puts at each place there, as a door's `from` writes its union's tag
/// and the value of its side. A claim that fails, a leaf that raises and a raise end the run, as they end the program's.
/// A function that reads anything else, memory, a field or a float, that calls, or whose claim is answered as a value,
/// never runs; a run that reads a word no step wrote or passes <see cref="MostSteps"/> steps knows nothing: the running
/// program decides.
/// </summary>
public sealed class Runs
{
    /// <summary>The most blocks a run enters before it leaves its answer to the running program.</summary>
    public const int MostSteps = 1 << 20;

    private readonly MirFunction _function;
    private readonly TypeTable _types;

    /// <summary>The parameter that holds the address its result is stored at, or null for a function that returns a word.</summary>
    private readonly MirLocal? _into;

    /// <summary>Each word the run put where its result is stored, at the steps from the address on, in the order it put them.</summary>
    private readonly List<(IReadOnlyList<MirStep> Steps, Int128 Word)> _stored = [];
    private readonly HashSet<MirStatement> _watched = new(ReferenceEqualityComparer.Instance);
    private readonly List<Int128> _claimed = [];
    private bool _failed;

    private Runs(MirFunction function, TypeTable types, MirStatement? watched, MirLocal? into = null)
    {
        _function = function;
        _types = types;
        _into = into;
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
    /// How a run of a function whose result is stored in bytes ends: it raised, or it stored <see cref="Words"/>, each at
    /// the steps from the address on, in the order it put them.
    /// </summary>
    public sealed record Stored(IReadOnlyList<(IReadOnlyList<MirStep> Steps, Int128 Word)> Words, bool Raised)
    {
        /// <summary>The word last put at a place whose steps from the address on <paramref name="place"/> admits, or null where none was.</summary>
        public Int128? At(Func<IReadOnlyList<MirStep>, bool> place)
        {
            Int128? word = null;
            foreach (var (steps, put) in Words)
            {
                if (place(steps))
                {
                    word = put;
                }
            }

            return word;
        }
    }

    /// <summary>
    /// Whether <paramref name="function"/> is one a run may run: each of its locals is an integer or a Bool, by
    /// <paramref name="types"/>, every statement assigns a word a use or a leaf answers, or checks a word, and every
    /// terminator goes on, branches on a comparison, returns or raises.
    /// </summary>
    public static bool Runnable(MirFunction function, TypeTable types) => Runnable(function, types, null);

    /// <summary>
    /// Whether <paramref name="function"/> is one a run may run, as <see cref="Runnable(MirFunction, TypeTable)"/> says,
    /// where <paramref name="into"/>, when it is given, is the parameter that holds the address its result is stored at,
    /// which it only writes through.
    /// </summary>
    private static bool Runnable(MirFunction function, TypeTable types, MirLocal? into)
    {
        for (var index = 0; index < function.Locals.Count; index++)
        {
            if (index == into?.Index)
            {
                continue;
            }

            if (types[function.Locals[index].Type] is not (ConcreteInteger or ConcreteBool))
            {
                return false;
            }
        }

        foreach (var block in function.Blocks)
        {
            foreach (var statement in block.Statements)
            {
                if (!Runnable(statement, into))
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

    /// <summary>
    /// How <paramref name="function"/>, whose result is stored in bytes at the address its first parameter holds, ends on
    /// <paramref name="arguments"/>, one for each of its other parameters: what it stored, or null where it is no
    /// function a run may run or the run knows nothing.
    /// </summary>
    public static Stored? Into(MirFunction function, TypeTable types, IReadOnlyList<Int128> arguments)
    {
        if (function.Returns is not null || function.Parameters.Count == 0)
        {
            return null;
        }

        var into = function.Parameters[0];
        if (types[function.Locals[into.Index].Type] is not ConcreteAddress || !Runnable(function, types, into))
        {
            return null;
        }

        var run = new Runs(function, types, null, into);
        if (run.Run(arguments) is not { } ending)
        {
            return null;
        }

        return new Stored(run._stored, ending.Raised);
    }

    /// <summary>
    /// Whether a run may run <paramref name="statement"/>: it checks a word, assigns a word a use or a leaf answers, or
    /// puts a word where the result is stored, through <paramref name="into"/>, at a tag, a payload or a field.
    /// </summary>
    private static bool Runnable(MirStatement statement, MirLocal? into)
    {
        if (statement is MirCheckFits { Fits.Answers: null })
        {
            return true;
        }

        if (statement is not MirPut put)
        {
            return statement is MirAssign { Value: MirUse or MirLeaf };
        }

        if (put.Target.Local != into || put.Target.Steps is not [MirDeref, ..])
        {
            return false;
        }

        return put.Target.Steps.Skip(1).All(step => step is MirTag or MirVariant or MirField);
    }

    private static Ending Raising => new(null, true);

    /// <summary>The run on <paramref name="arguments"/>: how it ends, or null when it knows nothing.</summary>
    private Ending? Run(IReadOnlyList<Int128> arguments)
    {
        var parameters = _function.Parameters.Where(parameter => parameter != _into).ToList();
        if (parameters.Count != arguments.Count)
        {
            return null;
        }

        var words = new Dictionary<MirLocal, Int128>();
        for (var index = 0; index < arguments.Count; index++)
        {
            words[parameters[index]] = arguments[index];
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

        if (statement is MirPut put)
        {
            if (Word(put.Value, words) is not { } stored)
            {
                return Step.Unknown;
            }

            _stored.Add((put.Target.Steps.Skip(1).ToList(), stored));
            return Step.On;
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
