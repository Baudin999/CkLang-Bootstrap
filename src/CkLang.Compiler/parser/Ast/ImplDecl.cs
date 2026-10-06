using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`impl Add&lt;i64, i64, i64&gt; { fn add(…) -> i64 = … }`: the trait it implements, at its arguments, and its methods.</summary>
public sealed class ImplDecl(
    SourceText file,
    Token keyword,
    TypeRef trait,
    Token open,
    IReadOnlyList<ImplMethod> methods,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public TypeRef Trait { get; } = trait;

    public Token Open { get; } = open;

    public IReadOnlyList<ImplMethod> Methods { get; } = methods;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Keyword, Trait, Open, .. Methods, Close];
}
