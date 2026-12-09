using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `fn made&lt;n: Size&gt;(a: T) where T is i8 or … effect Panic -> List&lt;T, size: n&gt;`: a function's header, in
/// the one order it is written, its recursion bound, its generics, its `where` clause and its effect row each when
/// present. A receive of an actor writes what it takes in place of generics, `fn receive&lt;Add, 64&gt;(m: Add)`: the
/// type of its message and the slots it reserves.
/// </summary>
public sealed class FnSignature(
    SourceText file,
    Token fn,
    RecursionBound? rec,
    Token name,
    ParameterList? generics,
    TypeArguments? takes,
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

    /// <summary>What a receive of an actor takes, `&lt;Add, 64&gt;`: its message's type, then its slots; null for any other function.</summary>
    public TypeArguments? Takes { get; } = takes;

    public ParameterList Parameters { get; } = parameters;

    public WhereClause? Where { get; } = where;

    public EffectRow? Row { get; } = row;

    public Token Arrow { get; } = arrow;

    public TypeRef Returns { get; } = returns;

    public override IEnumerable<object?> Parts() => [Fn, Rec, Name, Generics, Takes, Parameters, Where, Row, Arrow, Returns];
}
