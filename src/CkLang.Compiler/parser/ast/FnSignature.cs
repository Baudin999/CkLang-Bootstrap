using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `fn iadd&lt;T&gt;(a: T, b: T) where T is i8 or … effect Panic -> T`: a function's header, in the one order it is
/// written, its recursion bound, its generics, its `where` clause and its effect row each when present.
/// </summary>
public sealed class FnSignature(
    SourceText file,
    Token fn,
    RecursionBound? rec,
    Token name,
    ParameterList? generics,
    ParameterList parameters,
    WhereClause? where,
    EffectRow? row,
    Token arrow,
    TypeRef returns) : Node(file)
{
    public Token Fn { get; } = fn;

    /// <summary>`rec&lt;N&gt;`, the bound of a function that calls itself, or null.</summary>
    public RecursionBound? Rec { get; } = rec;

    public Token Name { get; } = name;

    public ParameterList? Generics { get; } = generics;

    public ParameterList Parameters { get; } = parameters;

    public WhereClause? Where { get; } = where;

    public EffectRow? Row { get; } = row;

    public Token Arrow { get; } = arrow;

    public TypeRef Returns { get; } = returns;

    public override IEnumerable<object?> Parts() => [Fn, Rec, Name, Generics, Parameters, Where, Row, Arrow, Returns];
}
