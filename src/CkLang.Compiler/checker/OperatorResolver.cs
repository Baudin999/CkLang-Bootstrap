using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves an operator application the way Operators.ck spells it: `a + b` is `trait.add(a, b)` and `!a` is
/// `trait.not(a)`, and the trait's impl is the one whose method takes the operand types, the stdlib's or the program's.
/// A stdlib impl's body names one Floor leaf, which the application reaches in place; a program's impl's method is
/// called, as a newtype's declared operator is. An operator without a trait has its body written out, and the HIR holds
/// an application of it as that body with the operands in place of the parameters: `a &amp;&amp; b` is
/// `if a { b } else { false }`. Which operator an application applies, and which trait and method an operator names,
/// the resolver settled.
/// </summary>
public sealed class OperatorResolver(TraitRoster roster, TypeResolver resolver, HirPhase phase, ErrorSink sink)
{
    private const string OperandSeparator = " and ";

    private const string LeafOnlyHelp =
        "This compiler resolves an impl whose body is one Floor leaf over its parameters in order, with `true` or `false` among them, as in `= Floor::iadd<i64>(a, b)` or `= Floor::ieq<Bool>(a, false)`.";

    private const string WrittenHelp =
        "This compiler lowers a written body that is an `if` over Bool parameters and answers a Bool, whose condition and branches each are a parameter, read once, or `true` or `false`, as in `if a { b } else { false }`.";

    /// <summary>
    /// Refuses <paramref name="written"/>, the `if` an operator's body is written out as, unless each parameter and the
    /// result of its declaration is <paramref name="truth"/>, the Bool.
    /// </summary>
    public void RequireWritten(HirIf written, CkType truth)
    {
        if (written.Declaration.Value is not { Operator: var declaration } || !OverTruth(declaration, truth))
        {
            throw Refuse.At(sink, written.Span, written.Word,
                $"`{written.Word.Text}` has its body written out in Operators.ck, and this compiler does not lower that body", WrittenHelp);
        }
    }

    /// <summary>Refuses <paramref name="application"/> of an operator without a trait whose body is no `if` the HIR holds in its place.</summary>
    public void RequireTrait(HirApply application)
    {
        if (Trait(Declaration(application)) is null)
        {
            throw Refuse.At(sink, application.Span, application.Operator,
                $"`{application.Operator.Text}` has its body written out in Operators.ck, and this compiler does not lower that body", WrittenHelp);
        }
    }

    private bool OverTruth(HirOperatorDecl declaration, CkType truth) =>
        declaration.Signature.Parameters.Parameters.Select(parameter => parameter.Type).Append(declaration.Signature.Returns)
            .All(type => resolver.Resolve(type) == truth);

    /// <summary>The declaration of the operator <paramref name="application"/> applies.</summary>
    public static HirOperatorDecl Declaration(HirApply application) => application.Declaration.Value.Operator;

    /// <summary>The trait the `trait:` attribute of <paramref name="declaration"/> names, or null.</summary>
    public static HirTrait? Trait(HirOperatorDecl declaration) =>
        declaration.Attributes.OfType<HirTypeAttribute>().FirstOrDefault(attribute => attribute.Name.Is(Syntax.Trait)) is { Type: HirNamedType named }
            ? (Refuse.Resolved(named.Symbol.Value) as TraitSymbol)?.Trait
            : null;

    /// <summary>The method of the body `trait.method(…)` of <paramref name="declaration"/>, or null when the body is written out.</summary>
    public static Token? Method(HirOperatorDecl declaration) =>
        declaration.Body.Tail is HirCall { Callee: HirField { Target: HirName witness } method } && witness.Name.Is(Syntax.Trait) ? method.Name : null;

    /// <summary>
    /// The impl of <paramref name="application"/>'s trait whose method takes <paramref name="operands"/>, and that
    /// method, found through the one roster of the stdlib's impls and the program's. Refused when none takes them.
    /// </summary>
    public (HirImpl Impl, HirFn Method) Answer(HirApply application, IReadOnlyList<CkType> operands)
    {
        var glyph = application.Operator.Text;
        var declaration = Declaration(application);
        if (Trait(declaration) is not { } trait || Method(declaration) is null)
        {
            throw Refuse.At(sink, application.Span, application.Operator,
                $"`{glyph}` names a trait in Operators.ck, and its body does not call that trait's method",
                "Write the body as the trait's method over the parameters, as in `= trait.add(a, b)`.");
        }

        return Impl(application, operands)
            ?? throw ExpectedLiterals.Operands(application).Zip(operands)
                .Select(operand => TypeParameters.Lacks(operand.First, operand.Second, $"no operator `{glyph}`", sink))
                .FirstOrDefault(lacks => lacks is not null)
                ?? Refuse.At(sink, application.Span, application.Operator,
                    $"`{glyph}` goes through `{trait.Head.Name.Text}`, and no impl of `{trait.Head.Name.Text}` takes {string.Join(OperandSeparator, operands)}",
                    operands.OfType<DistinctType>().FirstOrDefault() is { } distinct
                        ? $"`{distinct}` is a newtype, which has none of `{distinct.Representation}`'s operators until it declares them: write the impl, as in `{Declared(declaration, trait, operands)}`."
                        : "Write operands of one type that the stdlib implements the trait for, converting one with `::` if needed.",
                    ErrorCodes.NoOperatorImpl);
    }

    /// <summary>
    /// The impl <paramref name="declaration"/> goes through, written for <paramref name="operands"/> as a newtype
    /// declares it: each type parameter of its trait that an operand's parameter is declared as takes that operand's
    /// type, and any other, as the `R` of `Add&lt;A, B, R&gt;`, the first operand's, with the method's body left out.
    /// </summary>
    private static string Declared(HirOperatorDecl declaration, HirTrait trait, IReadOnlyList<CkType> operands)
    {
        var parameters = declaration.Signature.Parameters.Parameters;
        var generics = trait.Head.Generics?.Parameters ?? [];
        string Taken(string name) => (parameters.Zip(operands).FirstOrDefault(pair => Refuse.Text(pair.First.Type!.Span) == name).Second ?? operands[0]).ToString();
        string Spelled(HirType type) => Refuse.Text(type.Span) is var written && generics.Any(parameter => parameter.Name.Text == written) ? Taken(written) : written;
        var signature = string.Join(", ", parameters.Select(parameter => $"{parameter.Name.Text}: {Spelled(parameter.Type!)}"));
        return $"impl {trait.Head.Name.Text}<{string.Join(", ", generics.Select(parameter => Taken(parameter.Name.Text)))}> "
            + $"{{ fn {Method(declaration)!.Text}({signature}) -> {Spelled(declaration.Signature.Returns)} = … }}";
    }

    /// <summary>
    /// The Floor leaf the method of <paramref name="impl"/>, a stdlib impl, names over <paramref name="operands"/>,
    /// which the application reaches in place; null for a program's impl, whose method the application calls, as a call
    /// of it does: the program writes its body, which the checker reads as any function's.
    /// </summary>
    public ResolvedOperator? Leaf(HirApply application, HirImpl impl, HirFn implMethod, IReadOnlyList<CkType> operands) =>
        roster.InProgram(impl) ? null : FloorLeaf(application, impl, implMethod, operands);

    /// <summary>
    /// Whether <paramref name="application"/> answers <paramref name="type"/> over operands of <paramref name="type"/>:
    /// its trait's impl at that type returns it, as `Add&lt;u8, u8, u8&gt;` does and `Ord&lt;u8&gt;`, whose `lt` answers a
    /// Bool, does not.
    /// </summary>
    public bool Keeps(HirApply application, CkType type) =>
        Impl(application, [.. ExpectedLiterals.Operands(application).Select(_ => type)]) is { Method.Signature.Result: var result }
        && result.Read(phase) == type;

    /// <summary>
    /// The impl of <paramref name="application"/>'s trait whose method takes <paramref name="operands"/>, and that
    /// method; null when the operator has no trait or no impl takes them.
    /// </summary>
    private (HirImpl Impl, HirFn Method)? Impl(HirApply application, IReadOnlyList<CkType> operands) =>
        Declaration(application) is var declaration && Trait(declaration) is { } trait && Method(declaration) is { } method
            ? roster.Method(trait, method.Text, operands, application.Span, application.Operator)
            : null;

    private ResolvedOperator FloorLeaf(HirApply application, HirImpl impl, HirFn implMethod, IReadOnlyList<CkType> operands)
    {
        if (FloorCall(implMethod, ExpectedLiterals.Operands(application)) is not ({ } leaf, { } given, { } arguments)
            || leaf.Symbol.Value is not FunctionSymbol { Function: var declared })
        {
            throw Refuse.At(sink, application.Span, application.Operator,
                $"`{application.Operator.Text}` resolves to `{Named(impl, implMethod)}`, whose body is not one Floor leaf", LeafOnlyHelp);
        }

        RequireTypeArguments(application, Named(impl, implMethod), declared, given.Count);
        var result = Refuse.Usable(implMethod.Signature.Result.Read(phase));
        var first = operands[0];
        return new ResolvedOperator(FloorLeaves.Named(leaf.Name.Text), resolver.Resolve((HirType)given[0]), result == first ? first : result, arguments);
    }

    /// <summary>
    /// Refuses <paramref name="application"/> when the body of <paramref name="method"/>, so named, gives the Floor leaf
    /// <paramref name="leaf"/> other than one type argument per type parameter Floor.ckh declares.
    /// </summary>
    private void RequireTypeArguments(HirApply application, string method, HirFn leaf, int given)
    {
        var takes = leaf.Signature.Generics?.Parameters.Count ?? 0;
        if (given != takes)
        {
            throw Refuse.At(sink, application.Span, application.Operator,
                $"`{application.Operator.Text}` resolves to `{method}`, which gives `Floor::{leaf.Name.Text}` {given} type arguments, but it takes {takes}",
                "Give a Floor leaf one type argument per type parameter Floor.ckh declares, as in `Floor::ishl<i64, u8>(a, n)`.");
        }
    }

    /// <summary>How a message names <paramref name="method"/> of <paramref name="impl"/>: `Add&lt;i64, i64, i64&gt;::add`.</summary>
    private static string Named(HirImpl impl, HirFn method) => $"{impl.Written}::{method.Name.Text}";

    /// <summary>
    /// The leaf's segment, its type arguments, the first of which is the type it works at, and its arguments with the
    /// <paramref name="operands"/> standing for the method's parameters, when the body is `Floor::leaf&lt;T&gt;(…)`, or
    /// `Floor::ishl&lt;T, N&gt;(…)` with the shift's count type, over the method's own parameters in order, with `true` or
    /// `false` among them; else null.
    /// </summary>
    private static (HirPathSegment Leaf, IReadOnlyList<HirTypeArgument> Given, IReadOnlyList<HirExpression> Arguments)? FloorCall(HirFn method,
        IReadOnlyList<HirExpression> operands)
    {
        if (method.Body is not
            {
                Statements: [],
                Tail: HirCall
                {
                    Callee: HirPath { Segments: [{ Name: var floor, Arguments: null }, { Arguments: [HirType, ..] given } leaf] },
                } call,
            }
            || !floor.Is(Syntax.FloorModule))
        {
            return null;
        }

        var parameters = method.Signature.Parameters.Parameters.Select(parameter => parameter.Name.Text).ToList();
        var read = call.Arguments.Where(argument => argument is not HirBool).Select(argument => (argument as HirName)?.Name.Text);
        if (parameters.Count != operands.Count || !read.SequenceEqual(parameters))
        {
            return null;
        }

        var next = 0;
        return (leaf, given, [.. call.Arguments.Select(argument => argument is HirBool ? argument : operands[next++])]);
    }
}
