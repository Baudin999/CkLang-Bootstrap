using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A call as the terminator that runs its callee, which <paramref name="callee"/> names by its function id.</summary>
public sealed class CallTranslation(FunctionState state, Func<HirFn, MirFunctionId> callee, StoredTranslation stored)
{
    /// <summary>
    /// A call the checker read to a function that takes no type parameters: each argument converted to its parameter's
    /// type, or a value stored in bytes passed as its address, in the callee's order, and the result into a temporary of
    /// the call's type, after which the block the call returns to goes on. A call through a parameter of type `Fn`, or one that builds, reads a length or defers, does
    /// not lower yet.
    /// </summary>
    public MirOperand Translate(HirCall call)
    {
        var program = state.Program;
        if (program.Read(call.Site) is not { Applied: null, Types: [], Callee: { Body: not null } called } site
            || program.Read(called.Generics) is not [])
        {
            throw NotLowered.At(call);
        }

        var parameters = called.Signature.Parameters.Parameters;
        var arguments = site.Arguments.Select((argument, index) => Argument(argument, program.StoredOf(parameters[index]))).ToList();
        var result = state.NewLocal(call.Span, null, program.TypeOf(call));
        var returned = state.Builder.NewBlock();
        state.Builder.Seal(new MirCall(callee(called), arguments, result, returned));
        state.Builder.Start(returned);
        return new MirRead(result);
    }

    /// <summary>A scalar converted to its parameter's type, or the address of a value stored in bytes.</summary>
    private MirOperand Argument(HirExpression argument, CkType type) =>
        state.Layouts.IsScalar(type) ? state.Converted(argument, type) : state.Address(stored.Located(argument, type));
}
