using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves an operator application the way Operators.ck spells it: `a + b` is `trait.add(a, b)` and `!a` is
/// `trait.not(a)`, and the trait's impl is the one whose method takes the operand types, the stdlib's or the program's.
/// A stdlib impl's body that names one Floor leaf is reached in place by the application; any other impl's method is
/// called, as a newtype's declared operator is. An operator without a trait has its body written out, and the HIR holds
/// an application of it as that body with the operands in place of the parameters: `a &amp;&amp; b` is
/// `if a { b } else { false }`. Which operator an application applies, and which trait and method an operator names,
/// the resolver settled.
/// </summary>
public sealed class OperatorResolver(TraitRoster roster, TypeResolver resolver, HirPhase phase, ErrorSink sink)
{
    private readonly FloorBodies _bodies = new(resolver, phase);

    private const string OperandSeparator = " and ";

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

    /// <summary>Whether <paramref name="application"/> goes through a trait of one type parameter, as `Equals&lt;T&gt;` and `Ord&lt;T&gt;` are: both operands are of that type.</summary>
    public static bool OverOneType(HirApply application) =>
        Trait(Declaration(application)) is { Head.Generics: { Parameters.Count: 1 } };

    /// <summary>The method of the body `trait.method(…)` of <paramref name="declaration"/>, or null when the body is written out.</summary>
    public static Token? Method(HirOperatorDecl declaration) =>
        declaration.Body.Tail is HirCall { Callee: HirField { Target: HirName witness } method } && witness.Name.Is(Syntax.Trait) ? method.Name : null;

    /// <summary>
    /// The impl of <paramref name="application"/>'s trait whose method takes <paramref name="operands"/>, and that
    /// method, found through the one roster of the stdlib's impls and the program's. Refused when none takes them, and
    /// when the instance of the method the application makes is, as `Decimal&lt;65535&gt; * Decimal&lt;1&gt;` would take
    /// 65536 places.
    /// </summary>
    public (HirImpl Impl, HirFn Method) Answer(HirApply application, IReadOnlyList<CkType> operands)
    {
        var answer = Found(application, operands);
        var pinned = Pinned(answer.Method, operands);
        if (pinned.Length > 0)
        {
            var name = $"`{answer.Method.Name.Text}` at `{string.Join(", ", pinned.OfType<CkType>())}`";
            resolver.Instantiate(answer.Method, Substitution.At(answer.Method, pinned), [answer.Method.Signature], application.Span, name);
        }

        return answer;
    }

    /// <summary>The impl of <paramref name="application"/>'s trait whose method takes <paramref name="operands"/>, and that method; refused when none does.</summary>
    private (HirImpl Impl, HirFn Method) Found(HirApply application, IReadOnlyList<CkType> operands)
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
        string Taken(string name) => (parameters.Zip(operands).FirstOrDefault(pair => Spans.Text(pair.First.Type!.Span) == name).Second ?? operands[0]).ToString();
        string Spelled(HirType type) => Spans.Text(type.Span) is var written && generics.Any(parameter => parameter.Name.Text == written) ? Taken(written) : written;
        var signature = string.Join(", ", parameters.Select(parameter => $"{parameter.Name.Text}: {Spelled(parameter.Type!)}"));
        return $"impl {trait.Head.Name.Text}<{string.Join(", ", generics.Select(parameter => Taken(parameter.Name.Text)))}> "
            + $"{{ fn {Method(declaration)!.Text}({signature}) -> {Spelled(declaration.Signature.Returns)} = … }}";
    }

    /// <summary>
    /// The Floor leaf the method of <paramref name="impl"/>, a stdlib impl, names over <paramref name="operands"/>,
    /// which the application reaches in place; null for a method with a body of its own, a program's or the stdlib's,
    /// which the application calls, as a call of it does: the checker reads that body as any function's.
    /// </summary>
    public ResolvedOperator? Leaf(HirApply application, HirImpl impl, HirFn implMethod, IReadOnlyList<CkType> operands) =>
        roster.InProgram(impl) ? null : FloorLeaf(application, impl, implMethod, operands);

    /// <summary>
    /// Whether <paramref name="application"/> answers <paramref name="type"/> over operands of <paramref name="type"/>:
    /// its trait's impl at that type returns it, as `Add&lt;u8, u8, u8&gt;` does and `Ord&lt;u8&gt;`, whose `lt` answers a
    /// Bool, does not.
    /// </summary>
    public bool Keeps(HirApply application, CkType type)
    {
        IReadOnlyList<CkType> operands = [.. ExpectedLiterals.Operands(application).Select(_ => type)];
        return Impl(application, operands) is { Method: var method } && Answers(method, operands) == type;
    }

    /// <summary>
    /// What <paramref name="method"/>, an impl's method, answers over <paramref name="operands"/>: its result with each
    /// type and value parameter of a generic impl the part of its operand at its place, as `p` of `Decimal&lt;p&gt;` is 2
    /// over a `Decimal&lt;2&gt;`.
    /// </summary>
    private CkType Answers(HirFn method, IReadOnlyList<CkType> operands) =>
        Substitution.Of(Refuse.Usable(method.Signature.Result.Read(phase)), method, Pinned(method, operands));

    /// <summary>What each type and value parameter of <paramref name="method"/>, an impl's method, is pinned to by <paramref name="operands"/>.</summary>
    private CkType?[] Pinned(HirFn method, IReadOnlyList<CkType> operands)
    {
        var pinned = new CkType?[method.Generics.Read(phase)?.Count ?? 0];
        Substitution.Pin([.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase)).Zip(operands)], pinned);
        return pinned;
    }

    /// <summary>
    /// The impl of <paramref name="application"/>'s trait whose method takes <paramref name="operands"/>, and that
    /// method; null when the operator has no trait or no impl takes them.
    /// </summary>
    private (HirImpl Impl, HirFn Method)? Impl(HirApply application, IReadOnlyList<CkType> operands) =>
        Declaration(application) is var declaration && Trait(declaration) is { } trait && Method(declaration) is { } method
            ? roster.Method(trait, method.Text, operands.Count, operands, application.Span, application.Operator)
            : null;

    /// <summary>
    /// The Floor leaf the body of <paramref name="implMethod"/> names, at the type its first type argument writes, over
    /// <paramref name="operands"/>, answering what the method <see cref="Answers"/> over them; null when the body is
    /// more than one Floor leaf, which the application then calls.
    /// </summary>
    private ResolvedOperator? FloorLeaf(HirApply application, HirImpl impl, HirFn implMethod, IReadOnlyList<CkType> operands)
    {
        var result = Answers(implMethod, operands);
        var first = operands[0];
        if (result == first)
        {
            // An answer of the first operand's type is that operand's type itself, as the application reads it.
            result = first;
        }

        return _bodies.Leaf(implMethod, ExpectedLiterals.Operands(application), result);
    }
}
