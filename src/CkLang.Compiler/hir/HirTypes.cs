using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The HIR of what a declaration writes around its values: types, parameters, guards, the head of a declared type and
/// the traits a trait composes. None of it holds an expression, so none of it has sugar to remove; each part keeps the
/// tokens a message names.
/// </summary>
public static class HirTypes
{
    /// <summary>
    /// A named type, `Fn(…) -&gt; R`, whose parameters the parser reads as types alone, or a union of types, each side in
    /// the order it is written. Parentheses only group: the type they hold is the type.
    /// </summary>
    public static HirType Type(TypeRef type) => type switch
    {
        NamedTypeRef { Function: { } function } => new HirFnType(Spans.Of(type), [.. function.Parameters.Select(parameter => Type(parameter.Type!))],
            Type(function.Result)),
        NamedTypeRef named => new HirNamedType(Spans.Of(type), named.Name, Arguments(named.Arguments), [.. named.Through.Select(step => step.Name)]),
        UnionTypeRef union => new HirUnionType(Spans.Of(type), [.. union.Sides.Select(Type)]),
        GroupedTypeRef grouped => Type(grouped.Inner),
        _ => throw new InvalidOperationException($"compiler bug: `{type}` is a type of no kind the HIR knows"),
    };

    public static HirPathSegment Segment(PathSegment segment) => new(Spans.Of(segment), segment.Name, Arguments(segment.Arguments));

    /// <summary>The type <paramref name="parameter"/> writes, which the parser requires where it reads it.</summary>
    public static HirType Required(Parameter parameter) => Type(parameter.Type
        ?? throw new InvalidOperationException($"the parameter `{parameter.Name.Text}` reached the HIR without the type the parser requires of it"));

    /// <summary>The type <paramref name="parameter"/> writes, or null where it leaves it out.</summary>
    public static HirType? Written(Parameter parameter) => parameter.Type is { } type ? Type(type) : null;

    /// <summary>The type the field <paramref name="let"/> writes, which the parser requires of a state's field.</summary>
    public static HirType Required(LetStatement let) => Type(let.Type
        ?? throw new InvalidOperationException($"the field `{let.Name.Text}` reached the HIR without the type the parser requires of it"));

    /// <summary>The type <paramref name="let"/> writes, or null where it leaves it out and its binding takes its value's type.</summary>
    public static HirType? Written(LetStatement let) => let.Type is { } type ? Type(type) : null;

    /// <summary>The default <paramref name="parameter"/> gives, or null where it gives none.</summary>
    public static HirTypeArgument? Default(Parameter parameter) => parameter.Default is { } fallback ? Argument(fallback) : null;

    /// <summary>Each parameter of <paramref name="list"/> as the kind <paramref name="kind"/> makes of it.</summary>
    public static HirParameterList<TParameter> List<TParameter>(ParameterList list, Func<Parameter, TParameter> kind)
        where TParameter : HirParameter =>
        new(Spans.Of(list), list.Open, [.. list.Parameters.Select(kind)]);

    public static HirParameterList<TParameter>? Optional<TParameter>(ParameterList? list, Func<Parameter, TParameter> kind)
        where TParameter : HirParameter => list is null ? null : List(list, kind);

    /// <summary>The type <paramref name="declaration"/> declares, its <paramref name="name"/> and its generics, which span from the name.</summary>
    public static HirTypeHead<TParameter> Head<TParameter>(Node declaration, Token name, ParameterList? generics, Func<Parameter, TParameter> kind)
        where TParameter : HirParameter =>
        new(Spans.Written(declaration.File, TextSpan.Cover(name.Span, generics?.Span ?? name.Span)), name, Optional(generics, kind));

    public static HirWhere? Where(WhereClause? where) =>
        where is null ? null : new(Spans.Of(where), where.Keyword, [.. where.Guards.Select(Guard)], [.. where.Bounds.SelectMany(Comparisons)]);

    /// <summary>Each comparison of <paramref name="bound"/>, alone: `and` only joins them.</summary>
    private static IEnumerable<HirComparison> Comparisons(Bound bound) =>
        [Comparison(bound.First), .. bound.Joined.Select(joined => Comparison(joined.Comparison))];

    private static HirComparison Comparison(Comparison comparison) =>
        new(Spans.Of(comparison), Argument(comparison.Left), comparison.Written, Argument(comparison.Right));

    /// <summary>The traits a trait composes, each a type.</summary>
    public static HirTraitList Composes(ComposesClause composes) => new(Spans.Of(composes), [.. composes.Traits.Select(trait => Type(trait.Type!))]);

    /// <summary>What a newtype's `derive` says it inherits, each trait a `derive(…)` names as a type of no arguments; null for none.</summary>
    public static HirDerive? Derive(DeriveClause? derive) => derive switch
    {
        null => null,
        DeriveEvery every => new HirDeriveEvery(Spans.Of(every)),
        DeriveTraits listed => new HirDeriveTraits(new HirTraitList(Spans.Of(listed), [.. listed.Traits.Select(Derived)])),
        _ => throw new InvalidOperationException($"compiler bug: a derive of the kind {derive.GetType().Name}"),
    };

    /// <summary>A trait a `derive(…)` names, as a type of no arguments, which the resolver reads as a trait.</summary>
    private static HirNamedType Derived(DerivedTrait derived) => new(Spans.Of(derived), derived.Name, arguments: null);

    /// <summary>A guard: its first type, then each later one with the `or` or `and` the parser reads before it.</summary>
    private static HirGuard Guard(Guard guard) => new(Spans.Of(guard), guard.Name, Type(guard.Types[0].Type),
        [.. guard.Types.Skip(1).Select(joined => new HirJoinedType(
            Spans.Written(guard.File, TextSpan.Cover(joined.Joiner!.Span, joined.Type.Span)), joined.Joiner, Type(joined.Type)))]);

    /// <summary>
    /// What a type argument writes: a type, a size, or an operation on two sizes, as the parser grouped it.
    /// Parentheses only group: the size they hold is the size.
    /// </summary>
    public static HirTypeArgument Argument(ArgumentRef argument) => argument switch
    {
        TypeRef type => Type(type),
        SizeRef size => new HirSize(Spans.Of(size), size.Integer),
        TextRef text => new HirText(Spans.Of(text), text.Literal),
        SizeOperationRef operation => new HirSizeOperation(Spans.Of(operation), Argument(operation.Left), operation.Operator, Argument(operation.Right)),
        GroupedSizeRef grouped => Argument(grouped.Inner),
        _ => throw new InvalidOperationException($"compiler bug: `{argument}` is a type argument of no kind the HIR knows"),
    };

    /// <summary>The type arguments <paramref name="arguments"/> writes, or null when it is none.</summary>
    public static List<HirTypeArgument>? Arguments(TypeArguments? arguments) =>
        arguments is null ? null : [.. arguments.Arguments.Select(Argument)];

    /// <summary>One type argument: what it writes, named by its part when it names one.</summary>
    private static HirTypeArgument Argument(TypeArgument argument)
    {
        if (argument.Part is null)
        {
            return Argument(argument.Value);
        }

        return Part(argument);
    }

    /// <summary>
    /// A type argument named by its part, `size: n`, or through its trait, `Foo::x: n`, and the value an impl fixes for
    /// a field of its trait, `bar: 3`, which is written the same way.
    /// </summary>
    public static HirPart Part(TypeArgument argument)
    {
        var part = argument.Part ?? throw new InvalidOperationException($"compiler bug: `{argument}` names no part, which the parser reads before a part's value");
        var first = argument.Trait ?? part;
        return new HirPart(Spans.Written(argument.File, TextSpan.Cover(first.Span, argument.Value.Span)), argument.Trait, part, Argument(argument.Value));
    }
}
