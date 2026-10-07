using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `newtype List&lt;T, size: Size&gt; composes Collection&lt;T, size&gt;, Equals`: a newtype that is not a machine leaf,
/// by its name, its parameters and the traits it composes. String and List are stored the way the layout layer says.
/// </summary>
public sealed class NewtypeDecl(
    SourceText file,
    Token keyword,
    Token name,
    ParameterList? generics,
    ComposesClause composes) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public ParameterList? Generics { get; } = generics;

    public ComposesClause Composes { get; } = composes;

    public override void Accept(IItemVisitor visitor) => visitor.VisitNewtype(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Generics, Composes];
}
