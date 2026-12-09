using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// A function of a program run on words known when compiling, step by step as the machine runs it: what a call whose
/// every argument is known answers, and every value one of its claims checks on the way. A run reads integer words
/// alone, its parameters, its locals and constants, and answers each leaf and each comparison as
/// <see cref="KnownWords"/> does, the owner the folding pass shares. It follows each call the body makes into a frame of
/// its own that binds the callee's parameters to the words the call passes, and goes on in the caller with the word the
/// callee returns. A function whose result is stored in bytes writes it through the address its caller passes first,
/// which a run holds as the words it puts at each place there, as a door's `from` writes its union's tag and the value
/// of its side; a callee it passes that address on to, or the address of a part of it, writes there too. A claim that
/// fails, a leaf that raises and a raise end the run, in whichever frame, as they end the program's. A function that
/// reads anything else, memory, a field or a float, or that performs an operation of an effect, never runs, and a run
/// that calls one knows nothing; so does a run that reads a word no step wrote or takes more than
/// <see cref="MostSteps"/> steps, in all its frames together: the running program decides.
/// </summary>
public sealed class Runs
{
    /// <summary>
    /// The most steps a run takes, in all its frames together, before it leaves its answer to the running program: a
    /// step is a block it enters.
    /// </summary>
    public const int MostSteps = 1 << 20;

    private readonly MirProgram _program;
    private readonly Dictionary<MirFunction, bool> _followed = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each word the run put where its result is stored, at the steps from the address on, in the order it put them.</summary>
    private readonly List<(IReadOnlyList<MirStep> Steps, Int128 Word)> _stored = [];

    /// <summary>The least and the greatest value each claim checked, by the claim's statement.</summary>
    private readonly Dictionary<MirStatement, Interval> _checked = new(ReferenceEqualityComparer.Instance);

    /// <summary>The claim the run raised at, and the value it failed on; null when no claim failed.</summary>
    private (MirStatement Claim, Int128 Value)? _failed;

    /// <summary>How the run that <see cref="Of"/> ran ends; null when it knows nothing.</summary>
    private Ending? _ending;

    /// <summary>The frame of each call the run is in, the one it started with at the bottom.</summary>
    private readonly RunFrames _frames = new();

    /// <summary>The word of each operand of the leaf the run answers, read before it answers it.</summary>
    private readonly List<Int128> _operands = [];

    /// <summary>
    /// What a call passes for each parameter of its callee, read in its caller before the callee's frame is made: the
    /// address where the parameter is one, else the word.
    /// </summary>
    private readonly List<(Int128 Word, IReadOnlyList<MirStep>? Address)> _passed = [];

    private Runs(MirProgram program)
    {
        _program = program;
    }

    /// <summary>How a run that knows its end ends: it returns <see cref="Value"/>, null for no word, or it raises.</summary>
    public sealed record Ending(Int128? Value, bool Raised);

    /// <summary>
    /// What a claim checks as a function runs, in every frame of it: <see cref="Values"/> from the least value it
    /// checked to the greatest, empty where it never checked one, and <see cref="FailedOn"/>, the value the run raised
    /// at the claim on, null where it did not.
    /// </summary>
    public sealed record Claim(Interval Values, Int128? FailedOn);

    /// <summary>
    /// The run of <paramref name="function"/>, one of <paramref name="program"/> that
    /// <see cref="Runnable(MirFunction, TypeTable)"/> admits, on <paramref name="arguments"/>: how it ends and what
    /// each of its claims checks, which a proof may ask as often as it needs.
    /// </summary>
    public static Runs Of(MirProgram program, MirFunction function, IReadOnlyList<Int128> arguments)
    {
        var run = new Runs(program);
        run._ending = run.Run(function, arguments, into: null);
        return run;
    }

    /// <summary>How the run ends; null when it knows nothing.</summary>
    public Ending? Returned => _ending;

    /// <summary>
    /// What <paramref name="check"/>, a claim of the function, checks as it runs; null when the run knows nothing.
    /// </summary>
    public Claim? Claimed(MirStatement check)
    {
        if (_ending is null)
        {
            return null;
        }

        var values = _checked.GetValueOrDefault(check, new Interval(1, 0));
        Int128? failedOn = null;
        if (_failed is { } failed && ReferenceEqualityComparer.Instance.Equals(failed.Claim, check))
        {
            failedOn = failed.Value;
        }

        return new Claim(values, failedOn);
    }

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
    /// Whether <paramref name="function"/> is one a run may run on words alone: each of its parameters is an integer or
    /// a Bool, by <paramref name="types"/>, and its body is one a run follows.
    /// </summary>
    public static bool Runnable(MirFunction function, TypeTable types) => Runnable(function, types, stores: false);

    /// <summary>
    /// Whether <paramref name="function"/> is one a run may run: each of its parameters is an integer or a Bool, by
    /// <paramref name="types"/>, but the address its result is stored at, which comes first where it
    /// <paramref name="stores"/>; each other local is one of those or an address; every statement assigns a word a use
    /// or a leaf answers, or the address of a part of what an address points at, checks a word, or puts a word through
    /// an address; and every terminator goes on, branches on a comparison, returns, raises, or calls a function of the
    /// program, which the run follows.
    /// </summary>
    private static bool Runnable(MirFunction function, TypeTable types, bool stores)
    {
        var into = Into(function, types);
        foreach (var parameter in function.Parameters)
        {
            if (parameter == into && stores)
            {
                continue;
            }

            if (types[function.Locals[parameter.Index].Type] is not (ConcreteInteger or ConcreteBool))
            {
                return false;
            }
        }

        foreach (var local in function.Locals)
        {
            if (types[local.Type] is not (ConcreteInteger or ConcreteBool or ConcreteAddress))
            {
                return false;
            }
        }

        foreach (var block in function.Blocks)
        {
            if (!block.Statements.All(Runnable))
            {
                return false;
            }

            if (!Runnable(block.Terminator))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// Whether a run may run <paramref name="statement"/>: it checks a word, assigns a word a use or a leaf answers, or
    /// the address of a part of what an address points at, or puts a word through an address, at a tag, a payload or a
    /// field.
    /// </summary>
    private static bool Runnable(MirStatement statement)
    {
        if (statement is MirCheckFits { Fits.Answers: null })
        {
            return true;
        }

        if (statement is MirPut put)
        {
            return Pointed(put.Target);
        }

        if (statement is MirAssign { Value: MirAddress address })
        {
            return Pointed(address.Of);
        }

        return statement is MirAssign { Value: MirUse or MirLeaf };
    }

    /// <summary>Whether a run may run <paramref name="terminator"/>: it goes on, branches, returns, raises, or calls a function of the program.</summary>
    private static bool Runnable(MirTerminator terminator)
    {
        if (terminator is MirCall call)
        {
            return !call.Operation && call.Door is null;
        }

        return terminator is MirGoto or MirBranch or MirReturn or MirRaise;
    }

    /// <summary>Whether <paramref name="place"/> is a part of what an address points at: a tag, a payload or a field of it.</summary>
    private static bool Pointed(MirPlace place) =>
        place.Steps is [MirDeref, ..] && place.Steps.Skip(1).All(step => step is MirTag or MirVariant or MirField);

    /// <summary>The parameter that holds the address <paramref name="function"/>'s result is stored at, or null for one that returns a word.</summary>
    private static MirLocal? Into(MirFunction function, TypeTable types)
    {
        if (function.Returns is not null || function.Parameters.Count == 0)
        {
            return null;
        }

        var first = function.Parameters[0];
        if (types[function.Locals[first.Index].Type] is not ConcreteAddress)
        {
            return null;
        }

        return first;
    }

    /// <summary>
    /// How <paramref name="function"/>, one of <paramref name="program"/> whose result is stored in bytes at the address
    /// its first parameter holds, ends on <paramref name="arguments"/>, one for each of its other parameters: what it
    /// stored, or null where it is no function a run may run or the run knows nothing.
    /// </summary>
    public static Stored? Into(MirProgram program, MirFunction function, IReadOnlyList<Int128> arguments)
    {
        if (Into(function, program.Types) is not { } into || !Runnable(function, program.Types, stores: true))
        {
            return null;
        }

        var run = new Runs(program);
        if (run.Run(function, arguments, into) is not { } ending)
        {
            return null;
        }

        return new Stored(run._stored, ending.Raised);
    }

    private static Ending Raising => new(null, true);

    /// <summary>
    /// The run of <paramref name="function"/> on <paramref name="arguments"/>, one for each parameter but
    /// <paramref name="into"/>, which holds the address the result is stored at: how it ends, or null when it knows
    /// nothing.
    /// </summary>
    private Ending? Run(MirFunction function, IReadOnlyList<Int128> arguments, MirLocal? into)
    {
        var words = new Queue<Int128>(arguments);
        _frames.Push(function, null);
        foreach (var parameter in function.Parameters)
        {
            if (parameter == into)
            {
                _frames.Point(parameter, []);
                continue;
            }

            if (!words.TryDequeue(out var word))
            {
                return null;
            }

            _frames.Write(parameter, word);
        }

        if (words.Count != 0)
        {
            return null;
        }

        for (var step = 0; step < MostSteps; step++)
        {
            var block = _frames.Function.Blocks[_frames.At];
            foreach (var statement in block.Statements)
            {
                var ran = Ran(statement);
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
                    _frames.At = jump.Target.Index;
                    break;
                case MirBranch branch:
                    if (Holds(branch.Test) is not { } holds)
                    {
                        return null;
                    }

                    _frames.At = holds ? branch.Then.Index : branch.Else.Index;
                    break;
                case MirCall call:
                    if (!Called(call))
                    {
                        return null;
                    }

                    break;
                case MirReturn returned:
                    if (Returning(returned) is not { } ending)
                    {
                        return null;
                    }

                    var answered = _frames.Call;
                    _frames.Pop();
                    if (answered is null)
                    {
                        return ending;
                    }

                    if (!Answered(answered, ending))
                    {
                        return null;
                    }

                    break;
                default:
                    return Raising;
            }
        }

        return null;
    }

    /// <summary>
    /// Follows <paramref name="call"/>, made in the top frame, into a frame of its callee's on top, each parameter bound
    /// to what the call passes for it, a word, or an address the caller holds where the parameter is one. False where
    /// the callee is no function a run may run, or what the call passes is not known.
    /// </summary>
    private bool Called(MirCall call)
    {
        if (Followed(call) is not { } function)
        {
            return false;
        }

        _passed.Clear();
        for (var index = 0; index < function.Parameters.Count; index++)
        {
            var parameter = function.Parameters[index].Index;
            var argument = call.Arguments[index];
            if (_program.Types[function.Locals[parameter].Type] is ConcreteAddress)
            {
                if (argument is not MirRead { Local: var held } || _frames.Address(held) is not { } address)
                {
                    return false;
                }

                _passed.Add((0, address));
                continue;
            }

            if (Word(argument) is not { } word)
            {
                return false;
            }

            _passed.Add((word, null));
        }

        _frames.Push(function, call);
        for (var index = 0; index < function.Parameters.Count; index++)
        {
            var parameter = function.Parameters[index];
            var (word, address) = _passed[index];
            if (address is not null)
            {
                _frames.Point(parameter, address);
                continue;
            }

            _frames.Write(parameter, word);
        }

        return true;
    }

    /// <summary>
    /// The callee of <paramref name="call"/>, where a run may follow the call into it: a function
    /// <see cref="Runnable(MirFunction, TypeTable, bool)"/> admits, its result stored through the address the call passes
    /// first or returned as a word, asked once per callee in a run; null where the run cannot follow it.
    /// </summary>
    private MirFunction? Followed(MirCall call)
    {
        var function = _program.Functions[call.Callee.Index];
        if (call.Arguments.Count != function.Parameters.Count)
        {
            return null;
        }

        if (!_followed.TryGetValue(function, out var followed))
        {
            followed = Runnable(function, _program.Types, stores: true);
            _followed[function] = followed;
        }

        if (!followed)
        {
            return null;
        }

        return function;
    }

    /// <summary>
    /// Whether the caller, the top frame again, goes on after <paramref name="call"/>, its callee ended as
    /// <paramref name="ending"/>: the word it returns written into the call's destination, where the call takes one, and
    /// the caller at the block the call returns to. False where the call takes a word its callee does not return.
    /// </summary>
    private bool Answered(MirCall call, Ending ending)
    {
        if (call.Destination is { } destination)
        {
            if (ending.Value is not { } word)
            {
                return false;
            }

            _frames.Write(destination, word);
        }

        _frames.At = call.Return.Index;
        return true;
    }

    /// <summary>How one statement leaves the run: it goes on, it raises, or the run knows nothing.</summary>
    private enum Step
    {
        On,
        Raised,
        Unknown,
    }

    /// <summary>How <paramref name="returned"/> ends the call the top frame runs; null when its word is not known.</summary>
    private Ending? Returning(MirReturn returned)
    {
        if (returned.Value is null)
        {
            return new(null, false);
        }

        if (Word(returned.Value) is not { } value)
        {
            return null;
        }

        return new(value, false);
    }

    /// <summary>Runs <paramref name="statement"/> in the top frame.</summary>
    private Step Ran(MirStatement statement)
    {
        if (statement is MirCheckFits check)
        {
            if (Word(check.Value) is not { } value)
            {
                return Step.Unknown;
            }

            return Checked(statement, check.Fits, value);
        }

        if (statement is MirPut put)
        {
            if (Address(put.Target) is not { } place)
            {
                return Step.Unknown;
            }

            if (Word(put.Value) is not { } stored)
            {
                return Step.Unknown;
            }

            _stored.Add((place, stored));
            return Step.On;
        }

        var assign = (MirAssign)statement;
        if (assign.Value is MirAddress address)
        {
            if (Address(address.Of) is not { } part)
            {
                return Step.Unknown;
            }

            _frames.Point(assign.Target, part);
            return Step.On;
        }

        if (assign.Value is MirUse use)
        {
            if (Word(use.Operand) is not { } used)
            {
                return Step.Unknown;
            }

            _frames.Write(assign.Target, used);
            return Step.On;
        }

        var leaf = (MirLeaf)assign.Value;
        if (Answer(leaf) is not { } answer)
        {
            return Step.Unknown;
        }

        if (answer.Raises)
        {
            return Step.Raised;
        }

        if (leaf.Fits is { } fits)
        {
            if (fits.Answers is not null || !Words.Hold(answer.Exact))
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

        _frames.Write(assign.Target, word);
        return Step.On;
    }

    /// <summary>
    /// The steps from the address the run's result is stored at to <paramref name="place"/>, a part of what an address
    /// the top frame holds points at; null where the frame holds no address in its local.
    /// </summary>
    private IReadOnlyList<MirStep>? Address(MirPlace place)
    {
        if (_frames.Address(place.Local) is not { } address)
        {
            return null;
        }

        return [.. address, .. place.Steps.Skip(1)];
    }

    /// <summary>
    /// <paramref name="value"/> checked by <paramref name="statement"/> against <paramref name="fits"/>, kept among the
    /// values that claim checked: the run goes on when it holds, else it raises.
    /// </summary>
    private Step Checked(MirStatement statement, MirFits fits, Int128 value)
    {
        var values = Interval.Exactly(value);
        if (_checked.TryGetValue(statement, out var before))
        {
            values = new Interval(Int128.Min(before.Lo, value), Int128.Max(before.Hi, value));
        }

        _checked[statement] = values;
        if (fits.Holds(value))
        {
            return Step.On;
        }

        _failed = (statement, value);
        return Step.Raised;
    }

    /// <summary>What <paramref name="leaf"/> answers in the top frame; null when an operand is not known or it folds no answer.</summary>
    private KnownWords.Answer? Answer(MirLeaf leaf)
    {
        _operands.Clear();
        foreach (var argument in leaf.Arguments)
        {
            if (Word(argument) is not { } value)
            {
                return null;
            }

            _operands.Add(value);
        }

        return KnownWords.Of(leaf, _operands);
    }

    /// <summary>Whether the comparison <paramref name="test"/> holds in the top frame; null when an operand is not known.</summary>
    private bool? Holds(MirCompare test)
    {
        if (Word(test.Left) is not { } left)
        {
            return null;
        }

        if (Word(test.Right) is not { } right)
        {
            return null;
        }

        return KnownWords.Holds(test, left, right, _program.Types[Type(test.Left, _frames.Function)]);
    }

    /// <summary>The type of <paramref name="operand"/> of <paramref name="function"/>, a constant's own or the type of the local it reads.</summary>
    private static TypeId Type(MirOperand operand, MirFunction function)
    {
        if (operand is MirConstant constant)
        {
            return constant.Type;
        }

        return function.Locals[((MirRead)operand).Local.Index].Type;
    }

    /// <summary>The word <paramref name="operand"/> holds in the top frame: a constant, or a local the run wrote; null for any other.</summary>
    private Int128? Word(MirOperand operand)
    {
        if (operand is MirConstant constant)
        {
            return constant.Value;
        }

        if (operand is MirRead read)
        {
            return _frames.Word(read.Local);
        }

        return null;
    }
}
