using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A call, or an operator application that calls a program's impl method, as the terminator that runs its callee, the
/// instance of the function it reaches at the concrete types the call pins its type parameters to here, which
/// <paramref name="callee"/> names by its function id. A call to a function that recurses passes the level
/// <paramref name="recursion"/> answers last.
/// </summary>
public sealed class CallTranslation(Frame frame, Func<FunctionInstance, MirFunctionId> callee, StoredTranslation stored, RecursionTranslation recursion)
{
    private FunctionState State => frame.State;

    /// <summary>A call the checker read whose result is a scalar: the call, once its arguments are held, still to run into the local its value takes.</summary>
    public Translated Translate(HirCalling call)
    {
        var (function, arguments) = Site(call, []);
        return new Translated.Called(function, arguments);
    }

    /// <summary>A call of type Unit, which has no result to take: it runs for what it does.</summary>
    public void Perform(HirCalling call)
    {
        var (function, arguments) = Site(call, []);
        frame.Call(function, arguments, null);
    }

    /// <summary>A call whose result is stored in bytes, written at <paramref name="at"/>, whose address the callee takes first.</summary>
    public void Into(HirCalling call, MirPlace at)
    {
        var (function, arguments) = Site(call, [frame.Address(at)]);
        frame.Call(function, arguments, null);
    }

    /// <summary>
    /// The function the call runs and its arguments: <paramref name="first"/>, then each argument converted to its
    /// parameter's type, or a value stored in bytes passed as its address, in the callee's order, then the captures of
    /// each lambda passed to a parameter of type `Fn`, read where they lie as the call starts, then the level a function
    /// that recurses runs at. A call to a parameter of type `Fn` runs the instance this one was passed for it, and passes
    /// on the captures that arrived with it. The checker resolves every call it lets through to a function with a body:
    /// one written in the program, an impl's method or a provider's operation.
    /// </summary>
    private (MirFunctionId Function, IReadOnlyList<MirOperand> Arguments) Site(HirCalling call, IReadOnlyList<MirOperand> first)
    {
        if (call is HirCall applying && State.Applied(applying) is { } applied)
        {
            var bound = State.Bound(applied);
            return (callee(bound), [.. first, .. Values(applying.Arguments, State.Parameters(bound)), .. frame.Hidden(applied).Select(Read),
                .. recursion.Level(bound, call.Span)]);
        }

        if (State.Site(call) is not { Callee.Body: not null } site)
        {
            throw new InvalidOperationException("compiler bug: a call reaches no function with a body");
        }
        var instance = State.Callee(site);
        return (callee(instance), [.. first, .. Values(site.Arguments, State.Parameters(instance)), .. site.Arguments.SelectMany(Captures),
            .. recursion.Level(instance, call.Span)]);
    }

    /// <summary>
    /// Each of <paramref name="arguments"/> whose parameter takes a word, in order, as <see cref="Argument"/> passes it. An
    /// argument for a Unit parameter passes nothing, yet runs in its place among the others, whatever its form, and one
    /// for a parameter of type `Fn` has nothing to run.
    /// </summary>
    private IReadOnlyList<MirOperand> Values(IReadOnlyList<HirExpression> arguments, IReadOnlyList<CkType> parameters)
    {
        var taken = frame.Body.InOrder(arguments, (index, written) => Passing.Word(parameters[index]) ? Argument(arguments[index], parameters[index], written) : Performed(arguments[index]));
        return [.. taken.Where((_, index) => Passing.Word(parameters[index]))];
    }

    /// <summary>Runs <paramref name="argument"/>; the constant it answers stands in for the operand such an argument does not make, and is dropped.</summary>
    private MirOperand Performed(HirExpression argument)
    {
        frame.Body.Perform(argument);
        return frame.Constant(0, State.Int);
    }

    /// <summary>
    /// What a call passes for the captures of what <paramref name="argument"/> passes: what arrived for a parameter passed
    /// on, and else each local the lambda it passes reads, what arrived for a parameter of type `Fn` it reads in its
    /// place; none for a function by its name or a value.
    /// </summary>
    private IEnumerable<MirOperand> Captures(HirExpression argument) =>
        State.Passes(argument) is Passing.On on
            ? frame.Hidden(on.Parameter).Select(Read)
            : State.Captures(State.Passed(argument)).SelectMany(capture =>
                capture.Fn is { } parameter ? frame.Hidden(parameter).Select(Read) : capture.Type is UnitType ? [] : [Captured(capture.Local, capture.Type)]);

    /// <summary>The local <paramref name="local"/>, of <paramref name="type"/>, as a capture: a scalar's value, read where it lies, or the address where any other lies.</summary>
    private MirOperand Captured(HirNode local, CkType type) => Frame.Passed(type,
        () => frame.Placed(local) is { } at ? frame.Temporary(type, stored.Loaded(type, at)) : Read(frame.Local(local)),
        () => frame.Address(frame.Placed(local) ?? throw new InvalidOperationException("compiler bug: a capture is stored in bytes and lies nowhere")));

    private static MirOperand Read(MirLocal local) => new MirRead(local);

    /// <summary>
    /// A scalar converted to its parameter's type, or the address of a value stored in bytes, a copy of it when an
    /// argument after it may write, so the callee reads what the source passed.
    /// </summary>
    private MirOperand Argument(HirExpression argument, CkType type, bool written) => Frame.Passed(type,
        () => frame.Body.Converted(argument, type),
        () => frame.Address(written ? stored.Copied(argument, type) : stored.Located(argument, type)));
}
