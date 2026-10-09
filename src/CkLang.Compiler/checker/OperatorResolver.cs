using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves an operator application the way Operators.ck spells it: `a + b` is `trait.add(a, b)` and `!a` is
/// `trait.not(a)`, the trait's impl is the one whose method takes the operand types, and that impl's body names one
/// Floor leaf.
/// </summary>
public sealed class OperatorResolver(TraitRoster roster, OperatorTable operators, TypeResolver resolver)
{
    private const string ArgumentSeparator = ", ";

    private const string OperandSeparator = " and ";

    private const string LeafOnlyHelp =
        "This compiler resolves an impl whose body is one Floor leaf over its parameters in order, with `true` or `false` among them, as in `= Floor::iadd<i64>(a, b)` or `= Floor::ieq<Bool>(a, false)`.";

    public ResolvedOperator Resolve(OperatorExpression application, IReadOnlyList<CkType> operands)
    {
        var glyph = application.Operator.Text;
        var declaration = operators.Declaration(application);
        if (declaration.Trait is not { } trait || declaration.Method is null)
        {
            throw new DiagnosticException(application.File, application.Operator.Span,
                $"`{glyph}` has no trait in Operators.ck; its body is written out, and this compiler does not lower that body yet",
                "Write the condition with an operator that goes through a trait.");
        }

        var (impl, implMethod) = Impl(application, operands)
            ?? throw application.Operands.Zip(operands)
                .Select(operand => TypeParameter.Lacks(operand.First, operand.Second, $"no operator `{glyph}`"))
                .FirstOrDefault(lacks => lacks is not null)
                ?? new DiagnosticException(application.File, application.Operator.Span,
                    $"`{glyph}` goes through `{trait.Text}`, and no impl of `{trait.Text}` takes {string.Join(OperandSeparator, operands)}",
                    "Write operands of one type that the stdlib implements the trait for, converting one with `::` if needed.");
        return Leaf(application, impl, implMethod, operands);
    }

    /// <summary>
    /// Whether <paramref name="application"/> answers <paramref name="type"/> over operands of <paramref name="type"/>:
    /// its trait's impl at that type returns it, as `Add&lt;u8, u8, u8&gt;` does and `Ord&lt;u8&gt;`, whose `lt` answers a
    /// Bool, does not.
    /// </summary>
    public bool Keeps(OperatorExpression application, CkType type) =>
        Impl(application, [.. application.Operands.Select(_ => type)]) is { Method.Signature.Returns: var returns }
        && resolver.Resolve(returns) == type;

    /// <summary>
    /// The impl of <paramref name="application"/>'s trait whose method takes <paramref name="operands"/>, and that
    /// method; null when the operator has no trait or no impl takes them.
    /// </summary>
    private (ImplDecl Impl, FnDecl Method)? Impl(OperatorExpression application, IReadOnlyList<CkType> operands) =>
        operators.Declaration(application) is { Trait: { } trait, Method: { } method }
            ? roster.Method(trait.Text, method.Text, operands, application.File, application.Operator)
            : null;

    private ResolvedOperator Leaf(OperatorExpression application, ImplDecl impl, FnDecl implMethod, IReadOnlyList<CkType> operands)
    {
        var method = implMethod.Signature;
        if (FloorCall(implMethod, application.Operands) is not ({ } leaf, { } leafType, { } arguments) || !roster.IsLeaf(leaf.Text))
        {
            var typeArguments = string.Join(ArgumentSeparator,
                impl.Trait.Arguments?.Arguments.Select(argument => argument.File.Slice(argument.Type?.Span ?? argument.Size!.Span)) ?? []);
            throw new DiagnosticException(application.File, application.Operator.Span,
                $"`{application.Operator.Text}` resolves to `{impl.Trait.Name.Text}<{typeArguments}>::{method.Name.Text}`, whose body is not one Floor leaf",
                LeafOnlyHelp);
        }

        var result = resolver.Resolve(method.Returns);
        var first = operands[0];
        return new ResolvedOperator(FloorLeaves.Named(leaf.Text), resolver.Resolve(leafType), result == first ? first : result, arguments);
    }

    /// <summary>
    /// The leaf, its one type argument, and its arguments with the <paramref name="operands"/> standing for the method's
    /// parameters, when the body is `Floor::leaf&lt;T&gt;(…)` over the method's own parameters in order, with `true` or
    /// `false` among them; else null.
    /// </summary>
    private static (Token Leaf, TypeRef Type, IReadOnlyList<Expression> Arguments)? FloorCall(FnDecl method, IReadOnlyList<Expression> operands)
    {
        if (method.Body?.Value is not CallExpression
            {
                Callee: PathExpression
                {
                    Segments: [{ Name: var floor, Arguments: null }, { Name: var leaf, Arguments.Arguments: [{ Type: { } leafType }] }],
                },
            } call
            || !floor.Is(Syntax.FloorModule))
        {
            return null;
        }

        var parameters = method.Signature.Parameters.Parameters.Select(parameter => parameter.Name.Text).ToList();
        var read = call.Arguments.Where(argument => BoolExpression.Literal(argument.Value) is null)
            .Select(argument => (argument.Value as NameExpression)?.Name.Text);
        if (parameters.Count != operands.Count || !read.SequenceEqual(parameters))
        {
            return null;
        }

        var next = 0;
        return (leaf, leafType, [.. call.Arguments.Select(argument => BoolExpression.Literal(argument.Value) ?? operands[next++])]);
    }
}
