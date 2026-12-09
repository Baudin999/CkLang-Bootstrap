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
    public void Lambda(HirLambda lambda, FnType fn) => Typed(lambda, fn, answers: fn.Result);

    /// <summary>
    /// A lambda passed to a parameter of type <paramref name="fn"/> whose result the call pins by what the lambda's body
    /// answers: one parameter per parameter of fn, each of its type, and a body typed by itself. Answers its result.
    /// </summary>
    public CkType Answered(HirLambda lambda, FnType fn) => Typed(lambda, fn, answers: null).Result;

    /// <summary>
    /// The type a function value <paramref name="value"/> has by itself: a function passed by its name that has no type
    /// parameter has its parameters' types and its result, and a parameter of a function type its type. Null for any
    /// other value, a generic function among them, which is <see cref="At"/> the types it is passed.
    /// </summary>
    public FnType? Own(HirExpression value)
    {
        var symbol = Named.Of(value, state.Phase);
        if (Named.Function(symbol) is { } function)
        {
            if (Generic(function))
            {
                return null;
            }

            return Signature(function);
        }

        if (Named.Parameter(symbol) is { } parameter && state.Read(parameter.Stored) is FnType fn)
        {
            return fn;
        }

        return null;
    }

    /// <summary>
    /// The lambda passed as <paramref name="fn"/>, its body answering <paramref name="answers"/>, or what it answers by
    /// itself where that is null. Its scope is fenced: it reads the scopes around it and never writes them.
    /// </summary>
    private FnType Typed(HirLambda lambda, FnType fn, CkType? answers)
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

        var result = answers;
        arithmetic.Answering(null, () =>
        {
            choices.Open(lambda.Body);
            var tail = choices.Tail(lambda.Body, LambdaWithoutValue);
            if (answers is null)
            {
                result = Refuse.Usable(tail.Accept(checker));
            }
            else
            {
                checker.Expect(tail, answers);
            }
        });
        state.Scopes.Pop();
        state.Scopes.Pop();
        var typed = new FnType(fn.Parameters, result!);
        state.Typed(lambda, typed);
        return typed;
    }

    /// <summary>
    /// A function passed by its <paramref name="name"/> to a parameter of type <paramref name="fn"/>: each of its
    /// parameter types and its result are exactly fn's, since a size is part of a type. No pointer exists: a call to
    /// the parameter calls the function, which the call graph writes once every function is read. A `Fn` type has no mut
    /// parameter, so a function with one is passed as none: a call of the `Fn` would lend it no place.
    /// </summary>
    public IReadOnlyList<CkType> Pass(HirName name, HirFn function, FnType fn)
    {
        calls.RequireNoTest(name, function);
        var mut = function.Signature.Parameters.Parameters.FirstOrDefault(parameter => parameter.IsMut);
        if (mut is not null)
        {
            throw Refuse.At(state.Sink, name.Span, $"`{name.Name.Text}` has the mut parameter `{mut.Name.Text}`, which no `Fn` type has, so it is passed as no `Fn`",
                $"Call `{name.Name.Text}` itself, on the place it writes.", ErrorCodes.MutParameterAsFn);
        }

        var (signature, types) = At(name, function, fn.Parameters);
        if (signature != fn)
        {
            throw Refuse.At(state.Sink, name.Span, $"`{name.Name.Text}` is `{signature}`, but it is passed as `{fn}`",
                "Pass a function whose parameter and result types are exactly those of the `Fn`, or a lambda that converts.",
                ErrorCodes.Mismatch);
        }

        state.Typed(name, fn);
        return types;
    }

    /// <summary>The generic function <paramref name="value"/> names by its name, or null for any other value.</summary>
    public HirFn? GenericFunction(HirExpression value)
    {
        var function = Named.Function(Named.Of(value, state.Phase));
        if (function is null || !Generic(function))
        {
            return null;
        }

        return function;
    }

    /// <summary>
    /// <paramref name="function"/>, passed by its <paramref name="name"/> where its parameters take
    /// <paramref name="parameters"/>, and the types its type parameters stand for there: none where it has none, and
    /// for a generic function those its parameters' types pin from them, as a call pins them from its values, so `fn
    /// id(x: A) -&gt; A` passed where an Int goes in is `Fn(i64) -&gt; i64`. One its parameters leave unpinned is refused
    /// at the call, naming it: nothing says what it stands for.
    /// </summary>
    public (FnType Type, IReadOnlyList<CkType> Types) At(HirName name, HirFn function, IReadOnlyList<CkType> parameters)
    {
        var signature = Signature(function);
        if (!Generic(function))
        {
            return (signature, []);
        }

        var generics = state.Program.Read(function.Generics)!;
        var pinned = new CkType?[generics.Count];
        Substitution.Pin([.. signature.Parameters.Zip(parameters)], pinned);
        var loose = Array.IndexOf(pinned, null);
        if (loose >= 0)
        {
            var named = name.Name.Text;
            throw Refuse.At(state.Sink, name.Span, $"`{named}` is passed as a function, and nothing it is passed pins `{generics[loose].Name}` of it",
                $"Pass a function whose parameters' types give `{generics[loose].Name}`, or a lambda that calls `{named}`.", ErrorCodes.PassedUnpinned);
        }

        IReadOnlyList<CkType> types = [.. pinned.Select(type => type!)];
        checker.Written.Instantiate(function, Substitution.At(function, types), [function.Signature], name.Span,
            () => $"`{function.Name.Text}` at `{string.Join(", ", types)}`");
        return ((FnType)Substitution.Of(signature, function, types), types);
    }

    /// <summary>Whether <paramref name="function"/> has type parameters.</summary>
    private bool Generic(HirFn function) => state.Program.Read(function.Generics) is { Count: > 0 };

    /// <summary>The type of <paramref name="function"/> passed as a value: its parameters' types and its result.</summary>
    private FnType Signature(HirFn function) =>
        new([.. function.Signature.Parameters.Parameters.Select(parameter => Refuse.Usable(state.Program.Read(parameter.Stored)))],
            Refuse.Usable(state.Program.Read(function.Signature.Result)));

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
