using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `impl Add&lt;i64, i64, i64&gt; { fn add(…) -> i64 = … }`: its generics when present, as in `impl&lt;T&gt;`, the trait
/// it implements, at its arguments, a `where` clause when one is written, and its methods, each of which takes the
/// impl's generics as its own.
/// </summary>
public sealed class ImplDecl : Item
{
    public ImplDecl(SourceText file, Token keyword, ParameterList? generics, TypeRef trait, WhereClause? where, Token open,
        IReadOnlyList<FnDecl> methods, Token close)
        : base(file)
    {
        Keyword = keyword;
        Generics = generics;
        Trait = trait;
        Where = where;
        Open = open;
        Methods = methods;
        Close = close;
        foreach (var method in methods)
        {
            method.Impl = this;
        }
    }

    public Token Keyword { get; }

    public ParameterList? Generics { get; }

    public TypeRef Trait { get; }

    public WhereClause? Where { get; }

    public Token Open { get; }

    public IReadOnlyList<FnDecl> Methods { get; }

    public Token Close { get; }

    public override void Accept(IItemVisitor visitor) => visitor.VisitImpl(this);

    public override IEnumerable<object?> Parts() => [Keyword, Generics, Trait, Where, Open, .. Methods, Close];
}
