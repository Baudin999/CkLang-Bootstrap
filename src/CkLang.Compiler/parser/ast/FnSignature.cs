using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `fn iadd&lt;T&gt;(a: T, b: T) -> T where T is i8 or …`: a function's header, its generics, its effect row and its
/// `where` clause each when present.
/// </summary>
public sealed class FnSignature(
    SourceText file,
    Token fn,
    Token name,
    ParameterList? generics,
    ParameterList parameters,
    Token arrow,
    TypeRef returns,
    EffectRow? row,
    WhereClause? where) : Node(file)
{
    public Token Fn { get; } = fn;

    public Token Name { get; } = name;

    public ParameterList? Generics { get; } = generics;

    public ParameterList Parameters { get; } = parameters;

    public Token Arrow { get; } = arrow;

    public TypeRef Returns { get; } = returns;

    /// <summary>The effects the body incurs, or null when it incurs none.</summary>
    public EffectRow? Row { get; } = row;

    public WhereClause? Where { get; } = where;

    public override IEnumerable<object?> Parts() => [Fn, Name, Generics, Parameters, Arrow, Returns, Row, Where];
}
