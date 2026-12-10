using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `fn made&lt;n: Size&gt;(a: T) where T is i8 or … effect Panic -> List&lt;T, size: n&gt;`: a function's header, in
/// the one order it is written, its recursion bound, its generics, its `where` clause and its effect row each when
/// present. A receive of an actor writes what it takes in place of generics, `fn receive&lt;Add, 64&gt;(m: Add)`: the
/// type of its message and the slots it reserves. A function of a provider of several effects writes the effect whose
/// operation it answers before its name, `fn File::remove(path: String) -> …`. A Floor leaf of the kernel writes the
/// number of the syscall it makes after its name, `fn leaf { syscall: N } (code: Int) -> …`.
/// </summary>
public sealed class FnSignature(
    SourceText file,
    Token fn,
    RecursionBound? rec,
    AnsweredEffect? answers,
    Token name,
    AttributeBlock? attributes,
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

    /// <summary>`File::` before the name, the effect whose operation the function answers, or null.</summary>
    public AnsweredEffect? Answers { get; } = answers;

    public Token Name { get; } = name;

    /// <summary>`{ syscall: N }` after the name, the attributes of a Floor leaf of the kernel, or null.</summary>
    public AttributeBlock? Attributes { get; } = attributes;

    public ParameterList? Generics { get; } = generics;

    /// <summary>What a receive of an actor takes, `&lt;Add, 64&gt;`: its message's type, then its slots; null for any other function.</summary>
    public TypeArguments? Takes { get; } = takes;

    public ParameterList Parameters { get; } = parameters;

    public WhereClause? Where { get; } = where;

    public EffectRow? Row { get; } = row;

    public Token Arrow { get; } = arrow;

    public TypeRef Returns { get; } = returns;

    public override object?[] Parts() => [Fn, Rec, Answers, Name, Attributes, Generics, Takes, Parameters, Where, Row, Arrow, Returns];
}
