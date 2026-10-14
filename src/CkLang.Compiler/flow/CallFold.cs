using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Flow;

/// <summary>
/// The checker's fold, which also knows a call to a leaf: with every argument known, each parameter reads its
/// argument's value and the call is the value of the leaf's expression. Every value it settles must fit its type: the
/// argument its parameter's, an operator's the type it answers, a coercion's its target, and the call's its result.
/// A value that does not fit is refused at the call <paramref name="at"/>. Only the result lowers, as a constant, so
/// only the result must also fit the word.
/// </summary>
public sealed class CallFold(CheckedProgram program, HirCall at) : KnownValues(program.Phase)
{
    private readonly Dictionary<HirValueParameter, Int128> _bound = new(ReferenceEqualityComparer.Instance);

    public Int128? Value => at.Accept(this) is { } value ? Fit(value, program.TypeOf(at), at.Span) : null;

    public override Int128? VisitName(HirName name) =>
        Named.Of(name, Phase) is ParameterSymbol { Parameter: HirValueParameter parameter } && _bound.TryGetValue(parameter, out var value)
            ? value
            : base.VisitName(name);

    public override Int128? VisitApply(HirApply application) =>
        Fold(application, at) is { } value ? FitStep(value, program.TypeOf(application), at.Span) : null;

    public override Int128? VisitCoercion(HirCoercion coercion) =>
        base.VisitCoercion(coercion) is { } value ? FitStep(value, program.TypeOf(coercion), at.Span) : null;

    /// <summary>
    /// A call is known when its callee is a leaf and every argument is known; one that builds a variant, reads a list's
    /// length, applies a lambda or calls a method a guard gives, whose impl only a specialisation knows, never is. The call graph has no
    /// cycle.
    /// </summary>
    public override Int128? VisitCall(HirCall call)
    {
        if (program.Read(call.Builds) is not null || program.Read(call.Length) is not null || program.Calls.Deferred(call) is not null)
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
            _bound[parameter] = FitStep(argument!.Value, Substitution.Of(program.StoredOf(parameter), callee, site.Types), at.Span);
        }

        var value = tail.Accept(this);
        foreach (var parameter in parameters)
        {
            _bound.Remove(parameter);
        }

        return value is { } known ? FitStep(known, Substitution.Of(program.Read(callee.Signature.Result)!, callee, site.Types), at.Span) : null;
    }
}
