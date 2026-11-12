using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `newtype List&lt;T, size: Size&gt;`: a newtype that is neither a machine leaf nor a distinct type, by its name and its
/// parameters. The layout layer says how it is stored, and each trait it has comes from an `impl`.
/// </summary>
public sealed class NewtypeDecl(
    SourceText file,
    Token keyword,
    Token name,
    ParameterList? generics) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public ParameterList? Generics { get; } = generics;

    public override void Accept(IItemVisitor visitor) => visitor.VisitNewtype(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Generics];
}
