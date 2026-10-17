using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A call as the terminator that runs its callee, the instance of the function it reaches at the concrete types the call
/// pins its type parameters to here, which <paramref name="callee"/> names by its function id.
/// </summary>
public sealed class CallTranslation(Frame frame, Func<FunctionInstance, MirFunctionId> callee, StoredTranslation stored)
{
    private FunctionState State => frame.State;

    /// <summary>A call the checker read whose result is a scalar: its result into a temporary of the call's type.</summary>
    public MirOperand Translate(HirCall call)
    {
        var result = frame.NewLocal(call.Span, null, State.TypeOf(call));
        Call(call, [], result);
        return new MirRead(result);
    }

    /// <summary>A call whose result is stored in bytes, written at <paramref name="at"/>, whose address the callee takes first.</summary>
    public void Into(HirCall call, MirLocation at) => Call(call, [frame.Address(at)], null);

    /// <summary>
    /// The call: <paramref name="first"/>, then each argument converted to its parameter's type, or a value stored in
    /// bytes passed as its address, in the callee's order, and the word it returns into <paramref name="destination"/>
    /// when it returns one, after which the block the call returns to goes on. A call through a parameter of type `Fn`,
    /// or one that builds, does not lower yet.
    /// </summary>
    private void Call(HirCall call, IReadOnlyList<MirOperand> first, MirLocal? destination)
    {
        if (State.Site(call) is not { Applied: null, Callee.Body: not null } site)
        {
            throw NotLowered.At(call);
        }
        var instance = State.Callee(site);
        var arguments = site.Arguments.Zip(State.Parameters(instance), Argument).ToList();
        var returned = frame.Builder.NewBlock();
        frame.Builder.Seal(new MirCall(callee(instance), [.. first, .. arguments], destination, returned));
        frame.Builder.Start(returned);
    }

    /// <summary>
    /// A scalar converted to its parameter's type, or the address of a value stored in bytes. A function passed as a
    /// value, which is never stored, does not lower yet.
    /// </summary>
    private MirOperand Argument(HirExpression argument, CkType type) =>
        type is FnType ? throw NotLowered.At(argument)
        : frame.Layouts.IsScalar(type) ? frame.Body.Converted(argument, type)
        : frame.Address(stored.Located(argument, type));
}
