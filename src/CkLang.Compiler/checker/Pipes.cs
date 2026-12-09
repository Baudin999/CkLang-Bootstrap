using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks a pipe, `distance(g, 1, 6) |&gt; double |&gt; describe`. Each step is a plain call on the value coming down,
/// never a `Fn` value. A function by its name, or a `Fn` parameter, takes one parameter and declares no type parameter,
/// and its call on that value is checked as the direct call is. So the first step's mut parameter lends the chain's
/// first value as `f(a)` lends `a`, or the one side of it the step takes, where it lies; the answer of a step is a
/// call's answer, which no later step's mut parameter takes, as `f(g(a))` lends none. A lambda
/// step takes one parameter of the type it writes, and its body is code of the function around it, whose arithmetic
/// answers its failures as the code around it does; it keeps a lambda's fence, reading the scopes around it and never
/// writing them.
/// <para>
/// The parameter's type picks what a step takes. Of a union coming down, it names whole sides, one or several, each of
/// them coming down, and the step takes exactly those; every other side skips the rest of the chain as it is. A value
/// that is no union is one side, which the step takes whole as the direct call takes its argument: a literal typed by
/// the parameter, an integer that widens into it. The chain answers the last step's answer and every side that
/// skipped, as one flat union in which a type that comes out from two places is one side.
/// </para>
/// </summary>
public sealed class Pipes(CheckerState state, TypeChecker checker, Choices choices)
{
    private const string StepWithoutValue = "this lambda step's body ends without a value, and the chain goes on with what it answers";

    /// <summary>The type of <paramref name="pipe"/>: the last step's answer and every side a step skipped, each once.</summary>
    public CkType Check(HirPipe pipe)
    {
        var first = pipe.Steps[0];
        var parameter = Parameter(first);
        var coming = First(pipe.Operand, parameter.Type);
        var skipped = new List<CkType>();
        foreach (var step in pipe.Steps)
        {
            if (step != first)
            {
                parameter = Parameter(step);
            }

            var takes = state.Write(step.Takes, Takes(parameter, coming));
            Skip(coming, takes, skipped);
            HirExpression? source = null;
            if (step == first)
            {
                source = pipe.Operand;
            }

            coming = state.Write(step.Answers, Answer(step, parameter.Type, takes, source, Apart(takes, coming)));
        }

        return state.Typed(pipe, UnionType.Joined([.. UnionType.SidesOf(coming), .. skipped]));
    }

    /// <summary>
    /// The type of <paramref name="operand"/>, the chain's first value: typed by <paramref name="declared"/>, the first
    /// step's parameter, where that is no union and the operand a literal that takes its type from it, as the direct
    /// call's argument would be; else typed by itself.
    /// </summary>
    private CkType First(HirExpression operand, CkType? declared)
    {
        if (declared is null or UnionType)
        {
            return Refuse.Usable(operand.Accept(checker));
        }

        var typed = checker.Fits(operand, declared);
        if (typed)
        {
            return declared;
        }

        return Refuse.Usable(operand.Accept(checker));
    }

    /// <summary>
    /// Whether what a step <paramref name="takes"/> of a value of <paramref name="coming"/> is several sides of more,
    /// which do not lie in that value as a value of the smaller union: they are retagged into a value of their own. The
    /// whole value lies where it is, and one side lies in its payload.
    /// </summary>
    private static bool Apart(CkType takes, CkType coming) => takes != coming && takes is UnionType;

    /// <summary>Adds to <paramref name="skipped"/> each side of <paramref name="coming"/> a step that <paramref name="takes"/> leaves, once.</summary>
    private static void Skip(CkType coming, CkType takes, List<CkType> skipped)
    {
        var taken = UnionType.SidesOf(takes);
        foreach (var side in UnionType.SidesOf(coming))
        {
            if (taken.Contains(side) || skipped.Contains(side))
            {
                continue;
            }

            skipped.Add(side);
        }
    }

    /// <summary>
    /// What a step whose parameter is <paramref name="parameter"/> takes of a value of <paramref name="coming"/>: a value
    /// that is no union whole, when it meets a parameter that is no union; else the sides the parameter names, at least
    /// one side coming down and no side that does not. A step by a name that names no function takes all, and its call
    /// refuses it.
    /// </summary>
    private CkType Takes((CkType? Type, HirSpan At) parameter, CkType coming)
    {
        if (parameter.Type is not { } declared)
        {
            return coming;
        }

        if (coming is not UnionType && declared is not UnionType)
        {
            RequireMeets(declared, coming, parameter.At);
            return coming;
        }

        RequireSides(declared, coming, parameter.At);
        return declared;
    }

    /// <summary>Refuses a step of a parameter of <paramref name="declared"/> unless <paramref name="coming"/>, no union, meets it as a call's argument does.</summary>
    private void RequireMeets(CkType declared, CkType coming, HirSpan at)
    {
        if (TypeChecker.Meets(coming, declared, pins: false))
        {
            return;
        }

        throw Refuse.At(state.Sink, at, $"this step takes {declared}, and {coming} coming down is no value of it, so it would never run",
            $"Take {coming}, or a type it widens into.", ErrorCodes.PipeStepTakesNoSide);
    }

    /// <summary>Refuses a step whose parameter of <paramref name="declared"/> names no side of <paramref name="coming"/>, or names a side that does not come down.</summary>
    private void RequireSides(CkType declared, CkType coming, HirSpan at)
    {
        var sides = UnionType.SidesOf(coming);
        var named = UnionType.SidesOf(declared);
        if (!named.Any(sides.Contains))
        {
            throw Refuse.At(state.Sink, at, $"this step takes {declared}, which is no side of {coming} coming down, so it would never run",
                $"Take one of the sides coming down: {string.Join(", ", sides)}.", ErrorCodes.PipeStepTakesNoSide);
        }

        if (named.FirstOrDefault(side => !sides.Contains(side)) is { } absent)
        {
            throw Refuse.At(state.Sink, at, $"this step takes {declared}, and {absent} is no side of {coming} coming down",
                $"Name only sides coming down: {string.Join(", ", sides)}.", ErrorCodes.PipeStepTakesAbsentSide);
        }
    }

    /// <summary>
    /// The type of the one parameter of <paramref name="step"/> and where it is written, refused when the step takes
    /// another count of parameters, is generic, or is a lambda step whose parameter writes no type. A step by a name that
    /// names no function has none, and its call refuses it.
    /// </summary>
    private (CkType? Type, HirSpan At) Parameter(HirPipeStep step)
    {
        if (step is HirLambdaStep lambda)
        {
            return (Written(lambda), lambda.Span);
        }

        var callee = ((HirNamedStep)step).Call.Callee;
        if (Function(callee) is not { } function)
        {
            return (Applied(callee), callee.Span);
        }

        if (state.Program.Read(function.Generics) is not { } generics)
        {
            throw new ReportedRefusal();
        }

        if (generics.Count > 0)
        {
            throw Refuse.At(state.Sink, callee, $"`{Spans.Text(callee)}` is generic, so its parameter names no side for the step to take",
                "A step is a function of one concrete parameter, or a lambda of one typed parameter that calls the generic function.",
                ErrorCodes.PipeStepGeneric);
        }

        var parameters = function.Signature.Parameters.Parameters;
        RequireOne(parameters.Count, callee.Span);
        return (Refuse.Usable(state.Program.Read(parameters[0].Stored)), callee.Span);
    }

    /// <summary>The type <paramref name="step"/>'s one parameter writes, which picks what it takes.</summary>
    private CkType Written(HirLambdaStep step)
    {
        RequireOne(step.Parameters.Count, step.Span);
        var parameter = step.Parameters[0];
        if (parameter.Type is not { } type)
        {
            throw Refuse.At(state.Sink, parameter.Span, parameter.Name, $"the lambda step's parameter `{parameter.Name.Text}` writes no type, which picks the sides it takes",
                $"Write the type of the sides it takes, as in `({parameter.Name.Text}: Int) => …`.", ErrorCodes.PipeLambdaUntyped);
        }

        return checker.Written.ResolveParameter(type);
    }

    /// <summary>The parameter type of the `Fn` parameter <paramref name="callee"/> names, which the step calls, or null for any other name.</summary>
    private CkType? Applied(HirExpression callee)
    {
        if (Named.Parameter(Named.Of(callee, state.Phase)) is not { } parameter || state.Program.StoredOf(parameter) is not FnType fn)
        {
            return null;
        }

        RequireOne(fn.Parameters.Count, callee.Span);
        return fn.Parameters[0];
    }

    /// <summary>Refuses a step of <paramref name="count"/> parameters, written at <paramref name="at"/>, unless it takes one.</summary>
    private void RequireOne(int count, HirSpan at)
    {
        if (count != 1)
        {
            throw Refuse.At(state.Sink, at, $"this step takes {Plural.Of(count, "parameter")}, and a step takes one, the value coming down",
                "A function of more parameters becomes a step through a lambda, as in `|> (n: Int) => scale(2, n)`.", ErrorCodes.PipeStepArity);
        }
    }

    /// <summary>The function a step's <paramref name="callee"/> names, by its name or its path, or null.</summary>
    private HirFn? Function(HirExpression callee)
    {
        if (callee is HirPath { Segments: [_, var member] })
        {
            return Refuse.Resolved(member.Symbol.Value) switch
            {
                FunctionSymbol function => function.Function,
                OperationSymbol operation => operation.Operation,
                _ => null,
            };
        }

        return Named.Function(Named.Of(callee, state.Phase));
    }

    /// <summary>
    /// What <paramref name="step"/> answers on what it <paramref name="takes"/>: the call of the function by its name on
    /// the value coming down, which comes out of <paramref name="source"/>, the chain's first value, where it is one,
    /// retagged when <paramref name="apart"/>; or a lambda step's body, its parameter of <paramref name="declared"/>,
    /// the type it writes.
    /// </summary>
    private CkType Answer(HirPipeStep step, CkType? declared, CkType takes, HirExpression? source, bool apart)
    {
        if (step is HirNamedStep named)
        {
            state.Typed(named.Piped, takes);
            state.Write(named.Piped.Source, source);
            state.Write(named.Piped.Apart, apart);
            return Refuse.Usable(named.Call.Accept(checker));
        }

        var lambda = (HirLambdaStep)step;
        var written = declared ?? throw new InvalidOperationException("compiler bug: a lambda step whose parameter writes no type was let through");
        state.Scopes.Fence(lambda);
        state.Write(lambda.Parameters[0].Stored, written);
        choices.Open(lambda.Body);
        var answer = Refuse.Usable(choices.Tail(lambda.Body, StepWithoutValue).Accept(checker));
        state.Scopes.Pop();
        state.Scopes.Pop();
        return answer;
    }
}
