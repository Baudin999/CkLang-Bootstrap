using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `impl Add&lt;i64, i64, i64&gt; { fn add(…) -> i64 = … }`: its generics when present, as in `impl&lt;T&gt;`, the trait
/// it implements, at its arguments, and its methods.
/// </summary>
public sealed class ImplDecl(
    SourceText file,
    Token keyword,
    ParameterList? generics,
    TypeRef trait,
    Token open,
    IReadOnlyList<FnDecl> methods,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public ParameterList? Generics { get; } = generics;

    public TypeRef Trait { get; } = trait;

    public Token Open { get; } = open;

    public IReadOnlyList<FnDecl> Methods { get; } = methods;

    public Token Close { get; } = close;

    public override void Accept(IItemVisitor visitor) => visitor.VisitImpl(this);

    public override IEnumerable<object?> Parts() => [Keyword, Generics, Trait, Open, .. Methods, Close];
}
