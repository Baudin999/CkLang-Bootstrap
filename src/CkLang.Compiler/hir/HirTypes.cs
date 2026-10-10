using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The HIR of what a declaration writes around its values: types, parameters, guards and the traits a type composes.
/// None of it holds an expression, so none of it has sugar to remove; each part keeps the tokens a message names.
/// </summary>
public static class HirTypes
{
    public static HirType Type(TypeRef type) => new()
    {
        Span = Spans.Of(type),
        Name = type.Name,
        Arguments = Arguments(type.Arguments),
        Function = type.Function is { } function
            ? new HirFnType { Span = Spans.Of(function), Parameters = [.. function.Parameters.Select(Argument)], Result = Type(function.Result) }
            : null,
    };

    public static HirPathSegment Segment(PathSegment segment) =>
        new() { Span = Spans.Of(segment), Name = segment.Name, Arguments = Arguments(segment.Arguments) };

    public static HirParameter Parameter(Parameter parameter) =>
        new() { Span = Spans.Of(parameter), Name = parameter.Name, Type = parameter.Type is { } type ? Type(type) : null };

    public static HirParameterList List(ParameterList list) =>
        new() { Span = Spans.Of(list), Open = list.Open, Parameters = [.. list.Parameters.Select(Parameter)] };

    public static HirParameterList? Optional(ParameterList? list) => list is null ? null : List(list);

    public static HirWhere? Where(WhereClause? where) => where is null ? null : new()
    {
        Span = Spans.Of(where),
        Keyword = where.Keyword,
        Guards = [.. where.Guards.Select(guard => new HirGuard
        {
            Span = Spans.Of(guard),
            Name = guard.Name,
            Types = [.. guard.Types.Select(type => (type.Joiner, Type(type.Type)))],
        })],
    };

    public static HirComposes? Composes(ComposesClause? composes) => composes is null ? null : new()
    {
        Span = Spans.Of(composes),
        Keyword = composes.Keyword,
        Traits = [.. composes.Traits.Select(Argument)],
    };

    private static HirTypeArgument Argument(TypeArgument argument) =>
        new() { Span = Spans.Of(argument), Type = argument.Type is { } type ? Type(type) : null, Size = argument.Size };

    private static List<HirTypeArgument>? Arguments(TypeArguments? arguments) =>
        arguments is null ? null : [.. arguments.Arguments.Select(Argument)];
}
