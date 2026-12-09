using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `mock { let mut lines: List&lt;String, size: 16&gt; = []; fn line(text: String) -> Unit { … } }`: the stand-in a
/// provider holds beside its real operations, its state as `let` fields and a function for each operation, each in
/// source order.
/// </summary>
public sealed class MockBlock(SourceText file, Token keyword, Token open, IReadOnlyList<Node> members, Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Open { get; } = open;

    /// <summary>Its fields, each a `let`, and its functions, as the source writes them, in source order.</summary>
    public IReadOnlyList<Node> Members { get; } = members;

    public Token Close { get; } = close;

    /// <summary>Its state, each field a `let`, in source order.</summary>
    public IEnumerable<LetStatement> Fields => Members.OfType<LetStatement>();

    /// <summary>Its functions, one for each operation of the effect its module provides, in source order.</summary>
    public IEnumerable<FnDecl> Functions => Members.OfType<FnDecl>();

    public override void Accept(IItemVisitor visitor) => visitor.VisitMock(this);

    public override IEnumerable<object?> Parts() => [Keyword, Open, .. Members, Close];
}
