using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what a parameter of type `Fn` takes: a lambda written in the call, or a function passed by its name. A lambda
/// takes one parameter per parameter of the `Fn`, each of its type, and its body answers the `Fn`'s result in a fenced
/// scope, which reads the scopes around and never writes them. Its body is a function of its own, so its arithmetic
/// raises its claims. A function passed by its name has exactly the `Fn`'s parameter types and result. A lambda no
/// parameter of type `Fn` takes is no value.
/// </summary>
public sealed class Lambdas(CheckerState state, TypeChecker checker, Calls calls, Choices choices, ArithmeticCalls arithmetic)
{
    private const string LambdaParameter = "parameter";
    private const string LambdaWithoutValue = "this lambda's body ends without a value, and its type answers one";
    private const string LambdaTypeHelp = "Leave the type out, and the lambda takes it from its parameter, or write that type.";

    /// <summary>
    /// A lambda typed by itself, which no parameter of type `Fn` takes: stored, or written where a value is expected.
    /// One with a parameter that leaves out its type has nothing to give it one.
    /// </summary>
    public ReportedRefusal Unpassed(HirLambda lambda)
    {
        var untyped = lambda.Parameters.FirstOrDefault(parameter => parameter.Type is null);
        if (untyped is null)
        {
            return Refuse.At(state.Sink, lambda.Span,
                "a lambda is passed straight into a call, to a parameter of type `Fn(…) -> …`, and is no value to store",
                "Pass it to such a parameter, as in `count(n => n > 2, xs)`.", ErrorCodes.FnStored);
        }

        return Refuse.At(state.Sink, untyped.Span, untyped.Name,
            $"nothing gives the type of the lambda's parameter `{untyped.Name.Text}` here",
            "A lambda takes its parameter types from the parameter of type `Fn(…) -> …` it is passed to; pass it to one.",
            ErrorCodes.CannotInfer);
    }

    /// <summary>
    /// A lambda passed to a parameter of type <paramref name="fn"/>: one parameter per parameter of fn, each of its
    /// type, written or taken from fn, and a body that answers fn's result. Its scope is fenced: the lambda reads the
    /// scopes around it and never writes them.
    /// </summary>
    public void Lambda(HirLambda lambda, FnType fn)
    {
        if (lambda.Parameters.Count != fn.Parameters.Count)
        {
            throw Refuse.At(state.Sink, lambda.Span, $"this lambda takes {Plural.Of(lambda.Parameters.Count, LambdaParameter)}, but it is passed as `{fn}`",
                $"Write one parameter per parameter of `{fn}`.", ErrorCodes.Arity);
        }

        state.Scopes.Fence(lambda);
        foreach (var (parameter, type) in lambda.Parameters.Zip(fn.Parameters))
        {
            Bind(parameter.Stored, parameter.Type, type, $"`{fn}`", LambdaTypeHelp);
        }

        arithmetic.Answering(null, () =>
        {
            choices.Open(lambda.Body);
            checker.Expect(choices.Tail(lambda.Body, LambdaWithoutValue), fn.Result);
        });
        state.Scopes.Pop();
        state.Scopes.Pop();
        state.Typed(lambda, fn);
    }

    /// <summary>
    /// A function passed by its <paramref name="name"/> to a parameter of type <paramref name="fn"/>: each of its
    /// parameter types and its result are exactly fn's, since a size is part of a type. No pointer exists: a call to
    /// the parameter calls the function, which the call graph writes once every function is read. A `Fn` type has no mut
    /// parameter, so a function with one is passed as none: a call of the `Fn` would lend it no place.
    /// </summary>
    public void Pass(HirName name, HirFn function, FnType fn)
    {
        calls.RequireNoTest(name, function);
        var mut = function.Signature.Parameters.Parameters.FirstOrDefault(parameter => parameter.IsMut);
        if (mut is not null)
        {
            throw Refuse.At(state.Sink, name.Span, $"`{name.Name.Text}` has the mut parameter `{mut.Name.Text}`, which no `Fn` type has, so it is passed as no `Fn`",
                $"Call `{name.Name.Text}` itself, on the place it writes.", ErrorCodes.MutParameterAsFn);
        }

        var signature = new FnType([.. function.Signature.Parameters.Parameters.Select(parameter => Refuse.Usable(state.Program.Read(parameter.Stored)))],
            Refuse.Usable(state.Program.Read(function.Signature.Result)));
        if (signature != fn)
        {
            throw Refuse.At(state.Sink, name.Span, $"`{name.Name.Text}` is `{signature}`, but it is passed as `{fn}`",
                "Pass a function whose parameter and result types are exactly those of the `Fn`, or a lambda that converts.",
                ErrorCodes.Mismatch);
        }

        state.Typed(name, fn);
    }

    /// <summary>
    /// Binds a parameter of a lambda, whose type is <paramref name="written"/> where it writes one, to
    /// <paramref name="type"/>, which <paramref name="source"/> passes it, into <paramref name="stored"/>, as it writes it. A type it
    /// writes must be that type, or it is refused with <paramref name="help"/>; it is a parameter's, so it may be `Fn`.
    /// </summary>
    private void Bind(Slot<CkType> stored, HirType? written, CkType type, string source, string help)
    {
        var declared = type;
        if (written is not null)
        {
            declared = checker.Written.ResolveParameter(written);
            if (declared != type)
            {
                throw Refuse.At(state.Sink, written.Span, $"this parameter is {declared}, but {source} passes {type}", help, ErrorCodes.Mismatch);
            }
        }

        state.Write(stored, declared);
    }
}
