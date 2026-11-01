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
        "This compiler resolves an impl whose body is one Floor leaf over its parameters in order, with `true` or `false` among them, as in `= Floor::iadd<i64>(a, b)` or `= Floor::ieq<Bool>(a, false)`; a parameter of a newtype is read as its representation, `a::<i64>`, and the leaf's answer may be read as a newtype over its type, `Floor::iadd<i64>(a::<i64>, b::<i64>)::<Decimal<p>>`.";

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
    /// which the application reaches in place; null for a method with a body of its own, a program's or the stdlib's,
    /// which the application calls, as a call of it does: the checker reads that body as any function's.
    /// </summary>
    public ResolvedOperator? Leaf(HirApply application, HirImpl impl, HirFn implMethod, IReadOnlyList<CkType> operands) =>
        roster.Called(impl, implMethod) ? null : FloorLeaf(application, impl, implMethod, operands);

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
    private CkType Answers(HirFn method, IReadOnlyList<CkType> operands)
    {
        var pinned = new CkType?[method.Generics.Read(phase)?.Count ?? 0];
        foreach (var (parameter, operand) in method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase)).Zip(operands))
        {
            Substitution.Pin(parameter, operand, pinned);
        }

        return Substitution.Of(Refuse.Usable(method.Signature.Result.Read(phase)), method, pinned);
    }

    /// <summary>
    /// The impl of <paramref name="application"/>'s trait whose method takes <paramref name="operands"/>, and that
    /// method; null when the operator has no trait or no impl takes them.
    /// </summary>
    private (HirImpl Impl, HirFn Method)? Impl(HirApply application, IReadOnlyList<CkType> operands) =>
        Declaration(application) is var declaration && Trait(declaration) is { } trait && Method(declaration) is { } method
            ? roster.Method(trait, method.Text, operands, application.Span, application.Operator)
            : null;

    /// <summary>
    /// The Floor leaf the body of <paramref name="implMethod"/> names, at the type its first type argument writes, over
    /// <paramref name="operands"/>, answering what the method <see cref="Answers"/> over them.
    /// </summary>
    private ResolvedOperator FloorLeaf(HirApply application, HirImpl impl, HirFn implMethod, IReadOnlyList<CkType> operands)
    {
        if (FloorCall(implMethod, ExpectedLiterals.Operands(application)) is not ({ } leaf, { } given, { } arguments)
            || leaf.Symbol.Value is not FunctionSymbol { Function: var declared })
        {
            throw Refuse.At(sink, application.Span, application.Operator,
                $"`{application.Operator.Text}` resolves to `{Named(impl, implMethod)}`, whose body is not one Floor leaf", LeafOnlyHelp);
        }

        RequireTypeArguments(application, Named(impl, implMethod), declared, given.Count);
        var result = Answers(implMethod, operands);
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
    /// `false` among them; else null. A coercion between a newtype over a leaf type and that type changes no byte, so
    /// the body may read a parameter of a newtype as its representation, `a::&lt;i64&gt;`, and the leaf's answer as the
    /// method's result, a newtype over the type the leaf answers, `Floor::iadd&lt;i64&gt;(…)::&lt;Decimal&lt;p&gt;&gt;`: each
    /// is the operand, or the answer, in place.
    /// </summary>
    private (HirPathSegment Leaf, IReadOnlyList<HirTypeArgument> Given, IReadOnlyList<HirExpression> Arguments)? FloorCall(HirFn method,
        IReadOnlyList<HirExpression> operands)
    {
        var within = resolver.Within(method);
        if (method.Body is not { Statements: [], Tail: { } tail } || Unwrapped(method, tail, within) is not
            {
                Callee: HirPath { Segments: [{ Name: var floor, Arguments: null }, { Arguments: [HirType, ..] given } leaf] },
            } call
            || !floor.Is(Syntax.FloorModule))
        {
            return null;
        }

        var parameters = method.Signature.Parameters.Parameters;
        var read = call.Arguments.Where(argument => argument is not HirBool).Select(argument => Read(argument, parameters, within));
        if (parameters.Count != operands.Count || !read.SequenceEqual(parameters))
        {
            return null;
        }

        var next = 0;
        return (leaf, given, [.. call.Arguments.Select(argument => argument is HirBool ? argument : operands[next++])]);
    }

    /// <summary>
    /// The call <paramref name="tail"/>, the body of <paramref name="method"/>, is: itself, or the call whose answer it
    /// coerces into the method's result, a newtype over that answer's type, the leaf's first type argument; else null.
    /// <paramref name="within"/> reads the types the body writes.
    /// </summary>
    private HirCall? Unwrapped(HirFn method, HirExpression tail, TypeResolver within)
    {
        if (tail is not HirCoercion { Value: HirCall wrapped } coercion)
        {
            return tail as HirCall;
        }

        return wrapped.Callee is HirPath { Segments: [_, { Arguments: [HirType at, ..] }] }
            && within.Resolve(coercion.Target) is DistinctType result && result == method.Signature.Result.Read(phase)
            && result.Representation == within.Resolve(at)
            ? wrapped
            : null;
    }

    /// <summary>
    /// The parameter of <paramref name="parameters"/> <paramref name="argument"/> reads: by its name, or as the
    /// representation of the newtype it is of, which <paramref name="within"/> reads as the body writes it; else null.
    /// </summary>
    private HirValueParameter? Read(HirExpression argument, IReadOnlyList<HirValueParameter> parameters, TypeResolver within)
    {
        var named = argument is HirCoercion { Value: HirName inner } ? inner : argument as HirName;
        var parameter = parameters.FirstOrDefault(candidate => candidate.Name.Text == named?.Name.Text);
        return argument is not HirCoercion coercion || parameter is null ? parameter
            : parameter.Stored.Read(phase) is DistinctType distinct && within.Resolve(coercion.Target) == distinct.Representation ? parameter
            : null;
    }
}
