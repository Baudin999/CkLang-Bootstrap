using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A call as the terminator that runs its callee, the instance of the function it reaches at the concrete types the call
/// pins its type parameters to here, which <paramref name="callee"/> names by its function id.
/// </summary>
public sealed class CallTranslation(FunctionState state, Func<FunctionInstance, MirFunctionId> callee, StoredTranslation stored)
{
    /// <summary>A call the checker read whose result is a scalar: its result into a temporary of the call's type.</summary>
    public MirOperand Translate(HirCall call)
    {
        var result = state.NewLocal(call.Span, null, state.TypeOf(call));
        Call(call, [], result);
        return new MirRead(result);
    }

    /// <summary>A call whose result is stored in bytes, written at <paramref name="at"/>, whose address the callee takes first.</summary>
    public void Into(HirCall call, MirLocation at) => Call(call, [state.Address(at)], null);

    /// <summary>
    /// The call: <paramref name="first"/>, then each argument converted to its parameter's type, or a value stored in
    /// bytes passed as its address, in the callee's order, and the word it returns into <paramref name="destination"/>
    /// when it returns one, after which the block the call returns to goes on. A call through a parameter of type `Fn`,
    /// or one that builds or reads a length, does not lower yet.
    /// </summary>
    private void Call(HirCall call, IReadOnlyList<MirOperand> first, MirLocal? destination)
    {
        var program = state.Program;
        if (Site(call) is not { Applied: null, Callee: { Body: not null } called } site)
        {
            throw NotLowered.At(call);
        }
        var instance = new FunctionInstance(called, [.. site.Types.Select(state.Concrete)]);
        var parameters = called.Signature.Parameters.Parameters;
        var arguments = site.Arguments.Select((argument, index) => Argument(argument, instance.StoredOf(program, parameters[index]))).ToList();
        var returned = state.Builder.NewBlock();
        state.Builder.Seal(new MirCall(callee(instance), [.. first, .. arguments], destination, returned));
        state.Builder.Start(returned);
    }

    /// <summary>
    /// The site the checker read for <paramref name="call"/>, or null: a method a guard gives a type parameter,
    /// `t.area()`, is the site of the impl at the receiver's concrete type in this instance.
    /// </summary>
    private CallSite? Site(HirCall call)
    {
        var program = state.Program;
        return program.Calls.Deferred(call) is { Given: { } given }
            ? program.Calls.Site(call, state.TypeOf(given.Arguments[0]))
            : program.Read(call.Site);
    }

    /// <summary>
    /// A scalar converted to its parameter's type, or the address of a value stored in bytes. A function passed as a
    /// value, which is never stored, does not lower yet.
    /// </summary>
    private MirOperand Argument(HirExpression argument, CkType type) =>
        type is FnType ? throw NotLowered.At(argument)
        : state.Layouts.IsScalar(type) ? state.Body.Converted(argument, type)
        : state.Address(stored.Located(argument, type));
}
