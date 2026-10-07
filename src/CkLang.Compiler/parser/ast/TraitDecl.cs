using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`trait Add&lt;A, B, R&gt; { fn add(a: A, b: B) -> R }`: a trait, the traits it composes, and its methods.</summary>
public sealed class TraitDecl(
    SourceText file,
    Token keyword,
    Token name,
    ParameterList? generics,
    ComposesClause? composes,
    Token open,
    IReadOnlyList<FnDecl> methods,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public ParameterList? Generics { get; } = generics;

    public ComposesClause? Composes { get; } = composes;

    public Token Open { get; } = open;

    public IReadOnlyList<FnDecl> Methods { get; } = methods;

    public Token Close { get; } = close;

    public override void Accept(IItemVisitor visitor) => visitor.VisitTrait(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Generics, Composes, Open, .. Methods, Close];
}
