using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks a pipe, `distance(g, 1, 6) |&gt; double |&gt; describe`. Each step is a plain call on the value coming down,
/// never a `Fn` value. A function by its name takes one parameter and declares no type parameter, and its call on that
/// value is checked as the direct call is, so a mut parameter lends the chain's first value as `f(a)` lends `a`. A lambda
/// takes one parameter of the type it writes, and its body answers in a fenced scope, which reads the scopes around and
/// never writes them, as a lambda's does. It is code of the function it is written in, so its arithmetic answers its
/// failures as the code around it does, inside `T::checked(e)` too. The parameter's type picks the step's sides: it names whole sides of the value
/// coming down, one or several, each of them coming down, and the step takes exactly those. Every other side skips the
/// rest of the chain as it is. A value that is no union is one side. The chain answers the last step's answer and every
/// side that skipped, as one flat union in which a type that comes out from two places is one side.
/// </summary>
public sealed class Pipes(CheckerState state, TypeChecker checker, Choices choices)
{
    private const string StepWithoutValue = "this lambda step's body ends without a value, and the chain goes on with what it answers";

    /// <summary>The type of <paramref name="pipe"/>: the last step's answer and every side a step skipped, each once.</summary>
    public CkType Check(HirPipe pipe)
    {
        var coming = Refuse.Usable(pipe.Operand.Accept(checker));
        var skipped = new List<CkType>();
        foreach (var step in pipe.Steps)
        {
            var takes = state.Write(step.Takes, Takes(step, coming));
            foreach (var side in UnionType.SidesOf(coming))
            {
                if (!UnionType.SidesOf(takes).Contains(side) && !skipped.Contains(side))
                {
                    skipped.Add(side);
                }
            }

            var whole = step == pipe.Steps[0] && takes == coming ? pipe.Operand : null;
            coming = state.Write(step.Answers, Answer(step, takes, whole));
        }

        return state.Typed(pipe, UnionType.Joined([.. UnionType.SidesOf(coming), .. skipped]));
    }

    /// <summary>
    /// The sides <paramref name="step"/> takes of a value of <paramref name="coming"/>: what its parameter names, which
    /// names at least one side coming down and no side that does not.
    /// </summary>
    private CkType Takes(HirPipeStep step, CkType coming)
    {
        var (takes, at) = Parameter(step);
        if (takes is null)
        {
            return coming;
        }

        var sides = UnionType.SidesOf(coming);
        var named = UnionType.SidesOf(takes);
        if (!named.Any(sides.Contains))
        {
            throw Refuse.At(state.Sink, at, $"this step takes {takes}, which is no side of {coming} coming down, so it would never run",
                $"Take one of the sides coming down: {string.Join(", ", sides)}.", ErrorCodes.PipeStepTakesNoSide);
        }

        if (named.FirstOrDefault(side => !sides.Contains(side)) is { } absent)
        {
            throw Refuse.At(state.Sink, at, $"this step takes {takes}, and {absent} is no side of {coming} coming down",
                $"Name only sides coming down: {string.Join(", ", sides)}.", ErrorCodes.PipeStepTakesAbsentSide);
        }

        return takes;
    }

    /// <summary>
    /// The type of the one parameter of <paramref name="step"/> and where it is written, refused when the step takes
    /// another count of parameters, is generic, or is a lambda whose parameter writes no type. A step by a name that
    /// names no function has none, and its call refuses it.
    /// </summary>
    private (CkType? Type, HirSpan At) Parameter(HirPipeStep step)
    {
        if (step.Lambda is { } lambda)
        {
            return (Written(lambda), lambda.Span);
        }

        var callee = ((HirCall)step.Step).Callee;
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

    /// <summary>The type <paramref name="lambda"/>'s one parameter writes, which picks the sides it takes.</summary>
    private CkType Written(HirLambda lambda)
    {
        RequireOne(lambda.Parameters.Count, lambda.Span);
        var parameter = lambda.Parameters[0];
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
    /// What <paramref name="step"/> answers on the sides it <paramref name="takes"/>: a lambda's body, its parameter bound
    /// to them, or the call of the function by its name on the value coming down, which <paramref name="whole"/>, the
    /// chain's first value taken whole, is where it is one.
    /// </summary>
    private CkType Answer(HirPipeStep step, CkType takes, HirExpression? whole)
    {
        if (step.Lambda is not { } lambda)
        {
            var call = (HirCall)step.Step;
            var piped = (HirPiped)call.Arguments[0];
            state.Typed(piped, takes);
            state.Write(piped.Whole, whole);
            return Refuse.Usable(call.Accept(checker));
        }

        state.Scopes.Fence(lambda);
        state.Write(lambda.Parameters[0].Stored, takes);
        choices.Open(lambda.Body);
        var answer = Refuse.Usable(choices.Tail(lambda.Body, StepWithoutValue).Accept(checker));
        state.Scopes.Pop();
        state.Scopes.Pop();
        state.Typed(lambda, new FnType([takes], answer));
        return answer;
    }
}
