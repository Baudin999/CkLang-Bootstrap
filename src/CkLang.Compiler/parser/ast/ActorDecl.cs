using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `actor Tally { let mut count: Int = 0; fn start() -> Unit { … } fn receive&lt;Add, 64&gt;(m: Add) -> Int { … } }`:
/// a type of its own, its fields as `let` statements, which all its functions share, and its functions, in any order,
/// as the source writes them.
/// </summary>
public sealed class ActorDecl(SourceText file, Token keyword, Token name, Token open, IReadOnlyList<Node> members, Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token Open { get; } = open;

    /// <summary>Its fields, each a `let`, and its functions, as the source writes them, in source order.</summary>
    public IReadOnlyList<Node> Members { get; } = members;

    public Token Close { get; } = close;

    /// <summary>Its fields, each a `let`, in source order.</summary>
    public IEnumerable<LetStatement> Fields => Members.OfType<LetStatement>();

    /// <summary>Its functions, in source order: its receives, each written with what it takes, and its others.</summary>
    public IEnumerable<FnDecl> Functions => Members.OfType<FnDecl>();

    public override void Accept(IItemVisitor visitor) => visitor.VisitActor(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Open, .. Members, Close];
}
