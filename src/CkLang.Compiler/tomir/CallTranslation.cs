using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A call, or an operator application that calls an impl method, as the terminator that runs its callee, the
/// instance of the function it reaches at the concrete types the call pins its type parameters to here, which
/// <paramref name="callee"/> names by its function id. A call to a function that takes counts of levels passes the
/// counts <paramref name="recursion"/> answers last.
/// </summary>
public sealed class CallTranslation(Frame frame, Func<FunctionInstance, MirFunctionId> callee, StoredTranslation stored, RecursionTranslation recursion)
{
    private FunctionState State => frame.State;

    /// <summary>
    /// A call the checker read whose result is a scalar: the call, once its arguments are held, still to run into the
    /// local its value takes. A call past its bound answers a word in a block no path reaches, which the proofs drop as
    /// unreached.
    /// </summary>
    public Translated Translate(HirCalling call)
    {
        if (Site(call, []) is not { } runs)
        {
            return new Translated.Held(frame.Unreached(State.TypeOf(call)));
        }

        return new Translated.Called(runs.Function, runs.Arguments, runs.Operation, call.Id) { Lends = State.Lends(call) };
    }

    /// <summary>A call of type Unit, which has no result to take: it runs for what it does.</summary>
    public void Perform(HirCalling call)
    {
        if (Site(call, []) is { } runs)
        {
            frame.Call(runs.Function, runs.Arguments, runs.Operation, null, call.Id, lends: State.Lends(call));
        }
    }

    /// <summary>A call whose result is stored in bytes, written at <paramref name="at"/>, whose address the callee takes first.</summary>
    public void Into(HirCalling call, MirPlace at)
    {
        if (Site(call, [frame.Address(at)]) is { } runs)
        {
            frame.Call(runs.Function, runs.Arguments, runs.Operation, null, call.Id, lends: State.Lends(call));
        }
    }

    /// <summary>
    /// The value of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a value
    /// of <paramref name="into"/> by the `widen` <paramref name="widener"/> names, which the conversion at
    /// <paramref name="at"/> calls: a word passed and answered as a word, and a value stored in bytes passed as the
    /// address where it lies, answered at the address of <paramref name="target"/>, which the callee takes first.
    /// </summary>
    public void Widened(Widener widener, CkType from, CkType into, MirPlace source, MirPlace target, HirSpan at)
    {
        if (!into.Scalar)
        {
            if (Widen(widener, [frame.Address(target), frame.Address(source)], at) is { } stored)
            {
                frame.Call(stored.Function, stored.Arguments, false, null, at.Id);
            }

            return;
        }

        var value = frame.Temporary(from, stored.Loaded(from, source));
        stored.Put(into, target, Widened(widener, value, into, at).Operand(frame, () => frame.NewLocal(null, into)));
    }

    /// <summary>
    /// The call of the `widen` <paramref name="widener"/> names, which the conversion at <paramref name="at"/> makes, on
    /// <paramref name="value"/>, a word, answering a word of <paramref name="into"/>. A call whose callee lies past its
    /// bound raises, and answers a word no path reaches.
    /// </summary>
    public Translated Widened(Widener widener, MirOperand value, CkType into, HirSpan at)
    {
        if (Widen(widener, [value], at) is not { } call)
        {
            return new Translated.Held(frame.Unreached(into));
        }

        return new Translated.Called(call.Function, call.Arguments, false, at.Id);
    }

    /// <summary>
    /// <paramref name="literal"/>, a word, through <paramref name="door"/>: a call of its `from` on the literal's value,
    /// which the pass `Doors` runs while compiling and replaces by the word of the value the literal stands for. A
    /// `from` past its bound raises instead, and answers a word no path reaches.
    /// </summary>
    public Translated Opened(HirDoorLiteral literal, Door door)
    {
        if (Door(literal, door, null) is not var (function, arguments, opens))
        {
            return new Translated.Held(frame.Unreached(State.TypeOf(literal)));
        }

        return new Translated.Opened(function, arguments, opens, literal.Id);
    }

    /// <summary>
    /// <paramref name="literal"/>, a value stored in bytes, through <paramref name="door"/>, written at
    /// <paramref name="at"/>: a call of its `from` on the literal's value, which the pass `Doors` runs while compiling
    /// and replaces by the words of the value the literal stands for, each put where it lies at <paramref name="at"/>.
    /// </summary>
    public void Opened(HirDoorLiteral literal, Door door, MirPlace at)
    {
        if (Door(literal, door, at) is var (function, arguments, opens))
        {
            frame.Call(function, arguments, false, null, literal.Id, opens);
        }
    }

    /// <summary>
    /// The `from` <paramref name="door"/> names, which <paramref name="literal"/> goes through, the arguments it runs
    /// on, the literal's value then the counts of levels it takes, and what makes the call that door, writing a value
    /// stored in bytes at <paramref name="into"/>. Null where `from` lies past its bound, so the call raises instead.
    /// </summary>
    private (MirFunctionId Function, IReadOnlyList<MirOperand> Arguments, MirDoor Door)? Door(HirDoorLiteral literal, Door door, MirPlace? into)
    {
        var instance = State.Opened(door);
        if (recursion.Exceeds(instance))
        {
            recursion.Raise();
            return null;
        }

        var value = frame.Constant(literal.Known, door.Takes);
        int? side = null;
        if (door.Answers is UnionType union)
        {
            side = union.Tag(door.Side);
        }

        var opens = new MirDoor(frame.Id(door.Answers), side, into);
        return (callee(instance), [value, .. recursion.Counts(instance, literal.Span)], opens);
    }

    /// <summary>
    /// The `widen` <paramref name="widener"/> names, which the conversion at <paramref name="at"/> calls, and its
    /// arguments: <paramref name="first"/>, then the counts of levels it takes. Null where it lies past its bound, so
    /// the call raises instead.
    /// </summary>
    private (MirFunctionId Function, IReadOnlyList<MirOperand> Arguments)? Widen(Widener widener, IReadOnlyList<MirOperand> first, HirSpan at)
    {
        var instance = State.Widened(widener);
        if (recursion.Exceeds(instance))
        {
            recursion.Raise();
            return null;
        }

        return (callee(instance), [.. first, .. recursion.Counts(instance, at)]);
    }

    /// <summary>
    /// The function the call runs and its arguments: <paramref name="first"/>, then each argument converted to its
    /// parameter's type, or a value stored in bytes passed as its address, in the callee's order, then the closure of
    /// each function passed to a parameter of type `Fn`, its captures read where they lie as the call starts, then the
    /// counts of levels its callee takes. A call to a parameter of type `Fn` runs the instance this one was passed for
    /// it, called with what its arguments pass, and passes on the closure that arrived with it after theirs. The
    /// checker resolves every call it lets through to a function with a body: one written in the program, an impl's
    /// method or a provider's operation, which is an operation of its effect. A call whose callee lies past its bound
    /// runs no function: once its arguments ran, it raises, and the answer is null.
    /// </summary>
    private (MirFunctionId Function, IReadOnlyList<MirOperand> Arguments, bool Operation)? Site(HirCalling call, IReadOnlyList<MirOperand> first)
    {
        if (call is HirCall applying && State.Applied(applying) is { } applied)
        {
            var bound = State.Applying(applying, applied);
            return (callee(bound), [.. first, .. Values(applying.Arguments, bound), .. Closures(applying.Arguments),
                new MirRead(frame.Closure(applied)), .. recursion.Counts(bound, call.Span)], false);
        }

        if (State.Site(call) is not { Callee.Body: not null } site)
        {
            throw new InvalidOperationException("compiler bug: a call reaches no function with a body");
        }

        var instance = State.Callee(site);
        var values = Values(site.Arguments, instance);
        var closures = Closures(site.Arguments);
        if (recursion.Exceeds(instance))
        {
            recursion.Raise();
            return null;
        }

        var operation = site.Through is { Effect: not null };
        return (callee(instance), [.. first, .. values, .. closures, .. recursion.Counts(instance, call.Span)], operation);
    }

    /// <summary>
    /// Each of <paramref name="arguments"/> whose parameter of <paramref name="callee"/> takes a word, in order, as
    /// <see cref="Argument"/> passes it, or as a place a mut parameter takes. An argument for a Unit parameter passes
    /// nothing, yet runs in its place among the others, whatever its form, and one for a parameter of type `Fn` has
    /// nothing to run.
    /// </summary>
    private IReadOnlyList<MirOperand> Values(IReadOnlyList<HirExpression> arguments, FunctionInstance callee)
    {
        var parameters = State.Parameters(callee);
        var lent = State.Lent(callee);
        var takes = parameters.Select(ParameterPassing.Taken).ToList();
        var operands = frame.Body.InOrder(arguments, (index, written) => Operand(arguments[index], parameters[index], takes[index], lent[index], written));
        return [.. operands.Where((_, index) => takes[index])];
    }

    /// <summary>
    /// The operand <paramref name="argument"/> makes: the address where it lies when its parameter is mut, so the callee
    /// writes it there, a scalar's too; what <see cref="Argument"/> passes when its parameter takes a word; and what it
    /// performs otherwise.
    /// </summary>
    private MirOperand Operand(HirExpression argument, CkType parameter, bool takes, bool lent, bool written)
    {
        if (lent)
        {
            return frame.Address(stored.Located(argument, parameter));
        }

        if (takes)
        {
            return Argument(argument, parameter, written);
        }

        return Performed(argument);
    }

    /// <summary>Runs <paramref name="argument"/>; the constant it answers stands in for the operand such an argument does not make, and is dropped.</summary>
    private MirOperand Performed(HirExpression argument)
    {
        frame.Body.Perform(argument);
        return frame.Constant(0, State.Int);
    }

    /// <summary>The closure of each of <paramref name="arguments"/> that passes a function, in order; none for a value.</summary>
    private IReadOnlyList<MirOperand> Closures(IReadOnlyList<HirExpression> arguments)
    {
        var closures = new List<MirOperand>();
        foreach (var argument in arguments)
        {
            if (State.Passes(argument) is Passing.On on)
            {
                closures.Add(new MirRead(frame.Closure(on.Parameter)));
            }
            else if (State.Passed(argument) is { } passed)
            {
                closures.Add(Closure(passed));
            }
        }

        return closures;
    }

    /// <summary>
    /// The closure of <paramref name="passed"/>: each local the lambda it is an instance of reads, and the closure that
    /// arrived for a parameter of type `Fn` it reads in its place; nothing for a function by its name.
    /// </summary>
    private MirClosure Closure(FunctionInstance passed)
    {
        var type = frame.ClosureOf(passed);
        var captures = new List<MirOperand>();
        foreach (var capture in State.Captures(passed))
        {
            if (capture.Fn is { } parameter)
            {
                captures.Add(new MirRead(frame.Closure(parameter)));
            }
            else
            {
                captures.Add(Captured(capture.Local, capture.Type));
            }
        }

        return new MirClosure(type, captures);
    }

    /// <summary>The local <paramref name="local"/>, of <paramref name="type"/>, as a capture: a scalar's value, read where it lies, or the address where any other lies.</summary>
    private MirOperand Captured(HirNode local, CkType type) => ParameterPassing.Passed(type,
        () => frame.Placed(local) is { } at ? frame.Temporary(type, stored.Loaded(type, at)) : new MirRead(frame.Local(local)),
        () => frame.Address(frame.Placed(local) ?? throw new InvalidOperationException("compiler bug: a capture is stored in bytes and lies nowhere")));

    /// <summary>
    /// A scalar converted to its parameter's type, or the address of a value stored in bytes, a copy of it when an
    /// argument after it may write, so the callee reads what the source passed.
    /// </summary>
    private MirOperand Argument(HirExpression argument, CkType type, bool written) => ParameterPassing.Passed(type,
        () => frame.Body.Converted(argument, type),
        () => frame.Address(stored.Kept(argument, type, written)));
}
