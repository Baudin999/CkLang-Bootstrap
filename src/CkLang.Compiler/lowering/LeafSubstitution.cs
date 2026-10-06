using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// A substituted call: its leaf's expression lowers at the call, and each parameter it reads lowers its argument
/// there, in the caller's scope. No parameter takes a slot and no result does, except a parameter flow gave a slot,
/// whose argument lowers once, at the call, into a slot named after the instance, as in `double#1.x`.
/// </summary>
public sealed class LeafSubstitution(IrBuilder builder, Words words, LiteralWriter literals, CheckedProgram program, CallScope scope,
    Func<Expression, LoweredValue> lower)
{
    /// <summary>The call's value; a record or list result is written into <paramref name="destination"/> when it has one.</summary>
    public LoweredValue Lower(FnDecl callee, CallExpression call, Substituted substitution, LoweredValue? destination)
    {
        var prefix = scope.Next(callee.Name.Text);
        var parameters = callee.Signature.Parameters.Parameters
            .Zip(call.Arguments, (parameter, argument) => KeyValuePair.Create<Node, Func<LoweredValue>>(parameter,
                substitution.Slots.Contains(parameter)
                    ? Slot(prefix, parameter, argument.Value)
                    : scope.Later(() => Argument(parameter, argument.Value))))
            .ToList();
        return scope.Within(prefix, parameters, () => Tail(callee, destination));
    }

    /// <summary>A scalar argument lowered now into a slot of its own; a record or list one is read at its place.</summary>
    private Func<LoweredValue> Slot(string prefix, Parameter parameter, Expression argument)
    {
        var value = Argument(parameter, argument);
        if (value.Stored.IsScalar)
        {
            var type = program.Stored.Of(parameter);
            var place = IrPlace.Of(builder.NewSlot(type, $"{prefix}{parameter.Name.Text}"));
            words.Store(place, type, value);
            value = new LoweredValue(place, type);
        }

        return () => value;
    }

    private LoweredValue Argument(Parameter parameter, Expression argument) =>
        words.Convert(argument, lower(argument), program.Types.Of(argument), program.Stored.Of(parameter));

    private LoweredValue Tail(FnDecl callee, LoweredValue? destination)
    {
        var tail = CallFlow.Leaf(callee)!;
        var returns = program.Results.Of(callee);
        if (returns.IsScalar)
        {
            return words.Convert(tail, lower(tail), program.Types.Of(tail), returns);
        }

        var result = destination ?? new LoweredValue(IrPlace.Of(builder.NewSlot(returns, null)), returns);
        literals.WriteInto(result.Place, returns, tail);
        return result;
    }
}
