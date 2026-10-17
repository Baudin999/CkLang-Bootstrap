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

    /// <summary>A call the checker read whose result is a scalar: the call, once its arguments are held, still to run into the local its value takes.</summary>
    public Translated Translate(HirCall call)
    {
        var (function, arguments) = Site(call, []);
        return new Translated.Called(function, arguments, []);
    }

    /// <summary>A call whose result is stored in bytes, written at <paramref name="at"/>, whose address the callee takes first.</summary>
    public void Into(HirCall call, MirLocation at)
    {
        var (function, arguments) = Site(call, [frame.Address(at)]);
        frame.Call(function, arguments, null);
    }

    /// <summary>
    /// The function the call runs and its arguments: <paramref name="first"/>, then each argument converted to its
    /// parameter's type, or a value stored in bytes passed as its address, in the callee's order. A call through a
    /// parameter of type `Fn`, or one that builds, does not lower yet.
    /// </summary>
    private (MirFunctionId Function, IReadOnlyList<MirOperand> Arguments) Site(HirCall call, IReadOnlyList<MirOperand> first)
    {
        if (State.Site(call) is not { Applied: null, Callee.Body: not null } site)
        {
            throw NotLowered.At(call);
        }
        var instance = State.Callee(site);
        var parameters = State.Parameters(instance);
        return (callee(instance), [.. first, .. frame.Body.InOrder(site.Arguments, (index, written) => Argument(site.Arguments[index], parameters[index], written))]);
    }

    /// <summary>
    /// A scalar converted to its parameter's type, or the address of a value stored in bytes, a copy of it when an
    /// argument after it may write, so the callee reads what the source passed. A function passed as a value, which is
    /// never stored, does not lower yet.
    /// </summary>
    private MirOperand Argument(HirExpression argument, CkType type, bool written) =>
        type is FnType ? throw NotLowered.At(argument)
        : frame.Layouts.IsScalar(type) ? frame.Body.Converted(argument, type)
        : frame.Address(written ? stored.Copied(argument, type) : stored.Located(argument, type));
}
