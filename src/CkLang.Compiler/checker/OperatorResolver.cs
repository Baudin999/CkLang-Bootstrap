using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves an operator application the way Operators.ck spells it: `a + b` is `trait.add(a, b)` and `!a` is
/// `trait.not(a)`, the trait's impl is the one whose method takes the operand types, and that impl's body names one
/// Floor leaf. An operator without a trait has its body written out, and an application of it is that body with the
/// operands in place of the parameters: `a &amp;&amp; b` is `if a { b } else { false }`.
/// </summary>
public sealed class OperatorResolver(TraitRoster roster, OperatorTable operators, TypeResolver resolver)
{
    private const string ArgumentSeparator = ", ";

    private const string OperandSeparator = " and ";

    private const string LeafOnlyHelp =
        "This compiler resolves an impl whose body is one Floor leaf over its parameters in order, with `true` or `false` among them, as in `= Floor::iadd<i64>(a, b)` or `= Floor::ieq<Bool>(a, false)`.";

    private const string WrittenHelp =
        "This compiler lowers a written body that is an `if` over Bool parameters and answers a Bool, whose condition and branches each are a parameter, read once, or `true` or `false`, as in `if a { b } else { false }`.";

    /// <summary>
    /// The `if` an application of an operator whose body is written out stands for: the body's condition and branches,
    /// each operand read where the body reads its parameter. The body reads each parameter once, so an operand runs only
    /// when the branch that reads it runs, and `false &amp;&amp; f()` never calls `f`. Its parameters and its result are each
    /// <paramref name="truth"/>, the Bool. Null for an operator with a trait.
    /// </summary>
    public Choice? Body(OperatorExpression application, CkType truth)
    {
        var declaration = operators.Declaration(application);
        if (declaration.Trait is not null)
        {
            return null;
        }

        if (WrittenIf(declaration) is not { } body
            || !declaration.Parameters.Parameters.Select(parameter => parameter.Type).Append(declaration.Returns)
                .All(type => type is not null && resolver.Resolve(type) == truth))
        {
            throw new DiagnosticException(application.File, application.Operator.Span,
                $"`{application.Operator.Text}` has its body written out in Operators.ck, and this compiler does not lower that body",
                WrittenHelp);
        }

        var parameters = Names(declaration);
        return new Choice(Read(body.Condition, application, parameters), Block.Braceless(Read(body.Then.Tail!, application, parameters)),
            Block.Braceless(Read(body.Otherwise!.Tail!, application, parameters)));
    }

    /// <summary><paramref name="part"/> of a written body, with the operand in place of a parameter it reads.</summary>
    private static Expression Read(Expression part, OperatorExpression application, List<string> parameters) =>
        part is NameExpression name ? application.Operands[parameters.IndexOf(name.Name.Text)] : part;

    public ResolvedOperator Resolve(OperatorExpression application, IReadOnlyList<CkType> operands)
    {
        var glyph = application.Operator.Text;
        var declaration = operators.Declaration(application);
        if (declaration.Trait is not { } trait || declaration.Method is null)
        {
            throw new DiagnosticException(application.File, application.Operator.Span,
                $"`{glyph}` names a trait in Operators.ck, and its body does not call that trait's method",
                "Write the body as the trait's method over the parameters, as in `= trait.add(a, b)`.");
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

    /// <summary>
    /// The `if` <paramref name="declaration"/>'s body is, when its condition and its two branches each are a parameter
    /// or `true` or `false`, and it reads each parameter once; else null.
    /// </summary>
    private static Choice? WrittenIf(OperatorDecl declaration)
    {
        if (declaration.Choice is not { Then: { Statements.Count: 0, Tail: { } then }, Otherwise: { Statements.Count: 0, Tail: { } otherwise } } body)
        {
            return null;
        }

        Expression[] parts = [body.Condition, then, otherwise];
        var read = parts.OfType<NameExpression>().Select(name => name.Name.Text);
        return parts.All(part => part is BoolExpression or NameExpression) && read.Order().SequenceEqual(Names(declaration).Order())
            ? body
            : null;
    }

    private static List<string> Names(OperatorDecl declaration) =>
        [.. declaration.Parameters.Parameters.Select(parameter => parameter.Name.Text)];
}
