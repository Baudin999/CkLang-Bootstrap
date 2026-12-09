using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `impl Add&lt;i64, i64, i64&gt; { fn add(…) -> i64 = … }`: the trait it implements, at its arguments, whose names
/// bind its type parameters, a `where` clause when one is written, and its members in the order written: the value it
/// fixes for each field of its trait, as `bar: 3`, and its methods, each of which takes the impl's type parameters as
/// its own.
/// </summary>
public sealed class ImplDecl(
    SourceText file,
    Token keyword,
    TypeRef trait,
    WhereClause? where,
    Token open,
    IReadOnlyList<Node> members,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public TypeRef Trait { get; } = trait;

    public WhereClause? Where { get; } = where;

    public Token Open { get; } = open;

    /// <summary>Its fields' values and its methods, in the order written.</summary>
    public IReadOnlyList<Node> Members { get; } = members;

    /// <summary>The value it fixes for each field of its trait, `bar: 3`, a type argument named by its part.</summary>
    public IEnumerable<TypeArgument> Fields => Members.OfType<TypeArgument>();

    public IEnumerable<FnDecl> Methods => Members.OfType<FnDecl>();

    public Token Close { get; } = close;

    public override void Accept(IItemVisitor visitor) => visitor.VisitImpl(this);

    public override IEnumerable<object?> Parts() => [Keyword, Trait, Where, Open, .. Members, Close];
}
