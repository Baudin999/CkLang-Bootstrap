using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `trait Add&lt;A, B, R&gt; { fn add(a: A, b: B) -> R }`: a trait, the traits it composes, a `where` clause that guards
/// its type parameters when one is written, as `where C is Collection`, and its members in the order written: its
/// fields, as `bar: Int`, each a value parameter of every type that implements it, and its methods.
/// </summary>
public sealed class TraitDecl(
    SourceText file,
    Token keyword,
    Token name,
    ParameterList? generics,
    ComposesClause? composes,
    WhereClause? where,
    Token open,
    IReadOnlyList<Node> members,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public ParameterList? Generics { get; } = generics;

    public ComposesClause? Composes { get; } = composes;

    public WhereClause? Where { get; } = where;

    public Token Open { get; } = open;

    /// <summary>Its fields and its methods, in the order written.</summary>
    public IReadOnlyList<Node> Members { get; } = members;

    /// <summary>Its fields, `bar: Int`, each a name and the type of its value.</summary>
    public IEnumerable<Parameter> Fields => Members.OfType<Parameter>();

    public IEnumerable<FnDecl> Methods => Members.OfType<FnDecl>();

    public Token Close { get; } = close;

    public override void Accept(IItemVisitor visitor) => visitor.VisitTrait(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Generics, Composes, Where, Open, .. Members, Close];
}
