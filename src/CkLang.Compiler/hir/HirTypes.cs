using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The HIR of what a declaration writes around its values: types, parameters, guards, the head of a declared type and
/// the traits a type composes. None of it holds an expression, so none of it has sugar to remove; each part keeps the
/// tokens a message names.
/// </summary>
public static class HirTypes
{
    /// <summary>A named type, or `Fn(…) -&gt; R`, whose parameters the parser reads as types alone.</summary>
    public static HirType Type(TypeRef type) => type.Function is { } function
        ? new HirFnType(Spans.Of(type), [.. function.Parameters.Select(parameter => Type(parameter.Type!))], Type(function.Result))
        : new HirNamedType(Spans.Of(type), type.Name, Arguments(type.Arguments));

    public static HirPathSegment Segment(PathSegment segment) => new(Spans.Of(segment), segment.Name, Arguments(segment.Arguments));

    /// <summary><paramref name="parameter"/> as the kind <paramref name="kind"/> makes, from its span, its name and its type.</summary>
    public static TParameter Parameter<TParameter>(Parameter parameter, Func<HirSpan, Token, HirType?, TParameter> kind) =>
        kind(Spans.Of(parameter), parameter.Name, parameter.Type is { } type ? Type(type) : null);

    public static HirParameterList<TParameter> List<TParameter>(ParameterList list, Func<HirSpan, Token, HirType?, TParameter> kind)
        where TParameter : HirParameter =>
        new(Spans.Of(list), list.Open, [.. list.Parameters.Select(parameter => Parameter(parameter, kind))]);

    public static HirParameterList<TParameter>? Optional<TParameter>(ParameterList? list, Func<HirSpan, Token, HirType?, TParameter> kind)
        where TParameter : HirParameter => list is null ? null : List(list, kind);

    /// <summary>The type <paramref name="declaration"/> declares, its <paramref name="name"/> and its generics, which span from the name.</summary>
    public static HirTypeHead<TParameter> Head<TParameter>(Node declaration, Token name, ParameterList? generics, Func<HirSpan, Token, HirType?, TParameter> kind)
        where TParameter : HirParameter =>
        new(Spans.Written(declaration.File, TextSpan.Cover(name.Span, generics?.Span ?? name.Span)), name, Optional(generics, kind));

    public static HirWhere? Where(WhereClause? where) => where is null ? null : new(Spans.Of(where), where.Keyword, [.. where.Guards.Select(Guard)]);

    /// <summary>The traits a trait or a newtype composes, each a type.</summary>
    public static HirComposes Composes(ComposesClause composes) => new(Spans.Of(composes), [.. composes.Traits.Select(trait => Type(trait.Type!))]);

    /// <summary>A guard: its first type, then each later one with the `or` or `and` the parser reads before it.</summary>
    private static HirGuard Guard(Guard guard) => new(Spans.Of(guard), guard.Name, Type(guard.Types[0].Type),
        [.. guard.Types.Skip(1).Select(joined => new HirJoinedType(
            Spans.Written(guard.File, TextSpan.Cover(joined.Joiner!.Span, joined.Type.Span)), joined.Joiner, Type(joined.Type)))]);

    private static HirTypeArgument Argument(TypeArgument argument) =>
        argument.Type is { } type ? Type(type) : new HirSize(Spans.Of(argument), argument.Size!);

    private static List<HirTypeArgument>? Arguments(TypeArguments? arguments) =>
        arguments is null ? null : [.. arguments.Arguments.Select(Argument)];
}
