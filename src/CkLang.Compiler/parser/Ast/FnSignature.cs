using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `fn iadd&lt;T&gt;(a: T, b: T) -> T where T is i8 or …`: a function without a body. In Floor.ckh each one is a
/// machine leaf; in a trait each one is a method the impls write out.
/// </summary>
public sealed class FnSignature(
    SourceText file,
    Token fn,
    Token name,
    ParameterList? generics,
    ParameterList parameters,
    Token arrow,
    TypeRef returns,
    WhereClause? where) : Item(file)
{
    public Token Fn { get; } = fn;

    public Token Name { get; } = name;

    public ParameterList? Generics { get; } = generics;

    public ParameterList Parameters { get; } = parameters;

    public Token Arrow { get; } = arrow;

    public TypeRef Returns { get; } = returns;

    public WhereClause? Where { get; } = where;

    public override IEnumerable<object?> Parts() => [Fn, Name, Generics, Parameters, Arrow, Returns, Where];
}
