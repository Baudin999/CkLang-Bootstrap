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

    /// <summary>Whether each declaration whose body is written out as an `if` takes and answers only the Bool.</summary>
    private readonly Dictionary<OperatorDecl, bool> _overTruth = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The `if` <paramref name="application"/> stands for when its operator's body is written out, as
    /// <see cref="OperatorExpression.Written"/> holds it, or null for an operator with a trait. That body is refused at
    /// the application unless it is such an `if` whose parameters and result are each <paramref name="truth"/>, the
    /// Bool, which each declaration is checked for once.
    /// </summary>
    public Choice? Written(OperatorExpression application, CkType truth)
    {
        var declaration = operators.Declaration(application);
        if (declaration.Trait is not null)
        {
            return null;
        }

        return application.Written is { } written && OverTruth(declaration, truth)
            ? written
            : throw new DiagnosticException(application.File, application.Operator.Span,
                $"`{application.Operator.Text}` has its body written out in Operators.ck, and this compiler does not lower that body",
                WrittenHelp);
    }

    private bool OverTruth(OperatorDecl declaration, CkType truth)
    {
        if (!_overTruth.TryGetValue(declaration, out var over))
        {
            over = declaration.Parameters.Parameters.Select(parameter => parameter.Type).Append(declaration.Returns)
                .All(type => type is not null && resolver.Resolve(type) == truth);
            _overTruth.Add(declaration, over);
        }

        return over;
    }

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
        if (FloorCall(implMethod, application.Operands) is not ({ } leaf, { } given, { } arguments) || roster.Leaf(leaf.Text) is not { } declared)
        {
            throw new DiagnosticException(application.File, application.Operator.Span,
                $"`{application.Operator.Text}` resolves to `{Named(impl, method)}`, whose body is not one Floor leaf", LeafOnlyHelp);
        }

        RequireTypeArguments(application, Named(impl, method), declared, given.Count);
        var result = resolver.Resolve(method.Returns);
        var first = operands[0];
        return new ResolvedOperator(FloorLeaves.Named(leaf.Text), resolver.Resolve(given[0].Type!), result == first ? first : result, arguments);
    }

    /// <summary>
    /// Refuses <paramref name="application"/> when the body of <paramref name="method"/>, so named, gives the Floor leaf
    /// <paramref name="leaf"/> other than one type argument per type parameter Floor.ckh declares.
    /// </summary>
    private static void RequireTypeArguments(OperatorExpression application, string method, FnDecl leaf, int given)
    {
        var takes = leaf.Signature.Generics?.Parameters.Count ?? 0;
        if (given != takes)
        {
            throw new DiagnosticException(application.File, application.Operator.Span,
                $"`{application.Operator.Text}` resolves to `{method}`, which gives `Floor::{leaf.Name.Text}` {given} type arguments, but it takes {takes}",
                "Give a Floor leaf one type argument per type parameter Floor.ckh declares, as in `Floor::ishl<i64, u8>(a, n)`.");
        }
    }

    /// <summary>How a message names <paramref name="method"/> of <paramref name="impl"/>: `Add&lt;i64, i64, i64&gt;::add`.</summary>
    private static string Named(ImplDecl impl, FnSignature method)
    {
        var typeArguments = string.Join(ArgumentSeparator,
            impl.Trait.Arguments?.Arguments.Select(argument => argument.File.Slice(argument.Type?.Span ?? argument.Size!.Span)) ?? []);
        return $"{impl.Trait.Name.Text}<{typeArguments}>::{method.Name.Text}";
    }

    /// <summary>
    /// The leaf, its type arguments, the first of which is the type it works at, and its arguments with the <paramref name="operands"/>
    /// standing for the method's parameters, when the body is `Floor::leaf&lt;T&gt;(…)`, or `Floor::ishl&lt;T, N&gt;(…)`
    /// with the shift's count type, over the method's own parameters in order, with `true` or `false` among them; else
    /// null.
    /// </summary>
    private static (Token Leaf, IReadOnlyList<TypeArgument> Given, IReadOnlyList<Expression> Arguments)? FloorCall(FnDecl method, IReadOnlyList<Expression> operands)
    {
        if (method.Body?.Value is not CallExpression
            {
                Callee: PathExpression
                {
                    Segments: [{ Name: var floor, Arguments: null }, { Name: var leaf, Arguments.Arguments: [{ Type: not null }, ..] given }],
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
        return (leaf, given, [.. call.Arguments.Select(argument => BoolExpression.Literal(argument.Value) ?? operands[next++])]);
    }
}
