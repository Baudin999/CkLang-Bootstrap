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
        NamedTypeRef named => new HirNamedType(Spans.Of(type), named.Name, Arguments(named.Arguments), named.Module),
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

    public static HirWhere? Where(WhereClause? where) => where is null ? null : new(Spans.Of(where), where.Keyword, [.. where.Guards.Select(Guard)]);

    /// <summary>The traits a trait composes, each a type.</summary>
    public static HirComposes Composes(ComposesClause composes) => new(Spans.Of(composes), [.. composes.Traits.Select(trait => Type(trait.Type!))]);

    /// <summary>A guard: its first type, then each later one with the `or` or `and` the parser reads before it.</summary>
    private static HirGuard Guard(Guard guard) => new(Spans.Of(guard), guard.Name, Type(guard.Types[0].Type),
        [.. guard.Types.Skip(1).Select(joined => new HirJoinedType(
            Spans.Written(guard.File, TextSpan.Cover(joined.Joiner!.Span, joined.Type.Span)), joined.Joiner, Type(joined.Type)))]);

    /// <summary>
    /// A type, a size, or an operation on numbers, `a + b * c`, its operators applied by their precedence: `*`
    /// before `+` and `-`, each from the left.
    /// </summary>
    private static HirTypeArgument Argument(TypeArgument argument)
    {
        var operands = new Stack<HirTypeArgument>();
        var operators = new Stack<Token>();
        operands.Push(Operand(argument));
        foreach (var (applied, operand) in argument.Applied)
        {
            while (operators.Count > 0 && Binding(operators.Peek()) >= Binding(applied))
            {
                Apply(argument.File, operands, operators.Pop());
            }

            operators.Push(applied);
            operands.Push(Operand(operand));
        }

        while (operators.Count > 0)
        {
            Apply(argument.File, operands, operators.Pop());
        }

        return operands.Pop();
    }

    /// <summary>One number of a type argument, or the type it is: a size or a type.</summary>
    private static HirTypeArgument Operand(TypeArgument operand)
    {
        if (operand.Type is { } type)
        {
            return Type(type);
        }

        return new HirSize(Spans.Written(operand.File, operand.Size!.Span), operand.Size);
    }

    /// <summary>How tightly <paramref name="applied"/> binds: `*` tighter than `+` and `-`.</summary>
    private static int Binding(Token applied)
    {
        if (applied.Is(Syntax.Times))
        {
            return 2;
        }

        return 1;
    }

    /// <summary>Joins the last two of <paramref name="operands"/> by <paramref name="applied"/>, into one operation spanning both.</summary>
    private static void Apply(SourceText file, Stack<HirTypeArgument> operands, Token applied)
    {
        var right = operands.Pop();
        var left = operands.Pop();
        var span = Spans.Written(file, TextSpan.Cover(left.Span.Span, right.Span.Span));
        operands.Push(new HirSizeOperation(span, left, applied, right));
    }

    private static List<HirTypeArgument>? Arguments(TypeArguments? arguments) =>
        arguments is null ? null : [.. arguments.Arguments.Select(Argument)];
}
