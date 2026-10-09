using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// The checker's fold, which also knows a call to a leaf: with every argument known, each parameter reads its
/// argument's value and the call is the value of the leaf's expression. Every value it settles must fit its type: the
/// argument its parameter's, an operator's the type it answers, a coercion's its target, and the call's its result.
/// A value that does not fit is refused at the call <paramref name="at"/>. Only the result lowers, as a constant, so
/// only the result must also fit the word.
/// </summary>
public sealed class CallFold(CheckedProgram program, CallExpression at) : KnownValues(program.Operators, program.Known.Literals, program.Names)
{
    private readonly Dictionary<Node, Int128> _bound = new(ReferenceEqualityComparer.Instance);

    public Int128? Value => at.Accept(this) is { } value ? Fit(value, program.Types.Of(at), at) : null;

    public override Int128? VisitName(NameExpression name) =>
        _bound.TryGetValue(program.Names.Of(name), out var value) ? value : base.VisitName(name);

    public override Int128? VisitOperator(OperatorExpression application) =>
        Fold(application, at) is { } value ? FitStep(value, program.Types.Of(application), at) : null;

    public override Int128? VisitCoercion(CoercionExpression coercion) =>
        base.VisitCoercion(coercion) is { } value ? FitStep(value, program.Types.Of(coercion), at) : null;

    /// <summary>
    /// A call is known when its callee is a leaf and every argument is known; one that builds a variant, reads a list's
    /// length, applies a lambda or calls a method a guard gives, whose impl only a specialisation knows, never is. The call graph has no
    /// cycle.
    /// </summary>
    public override Int128? VisitCall(CallExpression call)
    {
        if (program.Variants.Has(call) || program.Lengths.Has(call) || program.Calls.Deferred(call) is not null)
        {
            return null;
        }

        var site = program.Calls.Site(call);
        var callee = site.Callee;
        if (CallFlow.Leaf(callee) is not { } tail)
        {
            return null;
        }

        var arguments = site.Arguments.Select(argument => argument.Accept(this)).ToList();
        if (arguments.Any(argument => argument is null))
        {
            return null;
        }

        var parameters = callee.Signature.Parameters.Parameters;
        foreach (var (parameter, argument) in parameters.Zip(arguments))
        {
            _bound[parameter] = FitStep(argument!.Value, Substitution.Of(program.Stored.Of(parameter), callee, site.Types), at);
        }

        var value = tail.Accept(this);
        foreach (var parameter in parameters)
        {
            _bound.Remove(parameter);
        }

        return value is { } known ? FitStep(known, Substitution.Of(program.Results.Of(callee), callee, site.Types), at) : null;
    }
}
