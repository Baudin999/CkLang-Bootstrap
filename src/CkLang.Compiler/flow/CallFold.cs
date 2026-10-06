using System.Globalization;
using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// The checker's fold, which also knows a call to a leaf: with every argument known, each parameter reads its
/// argument's value and the call is the value of the leaf's expression. Every value it settles must fit its type: the
/// argument its parameter's, an operator's the type it works at, a coercion's its target, and the call's its result.
/// A value that does not fit is refused at the call, never truncated and never left to wrap.
/// </summary>
public sealed class CallFold : KnownValues
{
    private readonly CheckedProgram _program;
    private readonly NodeTable<CallExpression, FnDecl> _callees = new();
    private readonly Dictionary<Node, Int128> _bound = new(ReferenceEqualityComparer.Instance);
    private CallExpression? _at;

    public CallFold(CheckedProgram program)
        : base(program.Known)
    {
        _program = program;
        foreach (var site in program.Calls.Sites)
        {
            _callees.Note(site.Call, site.Callee);
        }
    }

    /// <summary>The value <paramref name="call"/> folds to, or null when one value it reads is not known.</summary>
    public Int128? Of(CallExpression call)
    {
        _at = call;
        return call.Accept(this);
    }

    public override Int128? VisitName(NameExpression name) =>
        _bound.TryGetValue(_program.Names.Of(name), out var value) ? value : null;

    public override Int128? VisitBinary(BinaryExpression binary) =>
        base.VisitBinary(binary) is { } value ? Fit(value, _program.Operators.Of(binary).At) : null;

    public override Int128? VisitCoercion(CoercionExpression coercion) =>
        base.VisitCoercion(coercion) is { } value ? Fit(value, _program.Types.Of(coercion)) : null;

    /// <summary>A call is known when its callee is a leaf and every argument is known. The call graph has no cycle.</summary>
    public override Int128? VisitCall(CallExpression call)
    {
        var callee = _callees.Of(call);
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
            _bound[parameter] = Fit(argument!.Value, _program.Stored.Of(parameter));
        }

        var value = tail.Accept(this);
        foreach (var parameter in parameters)
        {
            _bound.Remove(parameter);
        }

        return value is { } known ? Fit(known, _program.Results.Of(callee)) : null;
    }

    private Int128 Fit(Int128 value, CkType type)
    {
        if (type is not IntegerType integer || integer.Holds(value))
        {
            return value;
        }

        var at = _at!;
        throw new DiagnosticException(at.File, at.Span,
            $"this call folds to the value {value.ToString(CultureInfo.InvariantCulture)} where `{integer}` holds {integer.Min} to {integer.Max}; a value known at compile time is refused, never truncated",
            "Call it with values whose result its types hold.", code: ErrorCodes.KnownValueDoesNotFit);
    }
}
