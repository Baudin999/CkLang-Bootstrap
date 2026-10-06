using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// The checker's fold, which also knows a call to a leaf: with every argument known, each parameter reads its
/// argument's value and the call is the value of the leaf's expression. Every value it settles must fit its type: the
/// argument its parameter's, an operator's the type it answers, a coercion's its target, and the call's its result.
/// A value that does not fit is refused at the call <paramref name="at"/>.
/// </summary>
public sealed class CallFold(CheckedProgram program, CallExpression at) : KnownValues(program.Operators, program.Known.Literals)
{
    private readonly Dictionary<Node, Int128> _bound = new(ReferenceEqualityComparer.Instance);

    /// <summary>The value the call folds to, or null when one value it reads is not known.</summary>
    public Int128? Value => at.Accept(this);

    public override Int128? VisitName(NameExpression name) =>
        _bound.TryGetValue(program.Names.Of(name), out var value) ? value : null;

    public override Int128? VisitBinary(BinaryExpression binary) =>
        base.VisitBinary(binary) is { } value ? Fit(value, program.Types.Of(binary), at) : null;

    public override Int128? VisitCoercion(CoercionExpression coercion) =>
        base.VisitCoercion(coercion) is { } value ? Fit(value, program.Types.Of(coercion), at) : null;

    /// <summary>A call is known when its callee is a leaf and every argument is known. The call graph has no cycle.</summary>
    public override Int128? VisitCall(CallExpression call)
    {
        var callee = program.Callee(call);
        if (CallFlow.Leaf(callee) is not { } tail)
        {
            return null;
        }

        var arguments = call.Arguments.Select(argument => argument.Value.Accept(this)).ToList();
        if (arguments.Any(argument => argument is null))
        {
            return null;
        }

        var parameters = callee.Signature.Parameters.Parameters;
        foreach (var (parameter, argument) in parameters.Zip(arguments))
        {
            _bound[parameter] = Fit(argument!.Value, program.Stored.Of(parameter), at);
        }

        var value = tail.Accept(this);
        foreach (var parameter in parameters)
        {
            _bound.Remove(parameter);
        }

        return value is { } known ? Fit(known, program.Results.Of(callee), at) : null;
    }
}
