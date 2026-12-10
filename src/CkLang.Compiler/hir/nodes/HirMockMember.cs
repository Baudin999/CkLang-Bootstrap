using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `StdioConsole::mock.lines`: a member of a module's mock, which only a test names. As a value it is a field of the
/// mock's state, which the test reads; as the callee of a call, `StdioConsole::mock.feed`, it is a function of the
/// mock, which the test calls. The builder leaves the names as written, and the resolver writes the member they name.
/// </summary>
public sealed class HirMockMember(HirSpan span, Token module, Token member) : HirExpression(span)
{
    /// <summary>The module whose mock it names a member of.</summary>
    public Token Module { get; } = module;

    /// <summary>The member of the mock it names, a field of its state or a function.</summary>
    public Token Member { get; } = member;

    /// <summary>The member it names. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override HirNode?[] Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Member, Symbol.Value)];

    protected override IHirSlot[] Slots() => [.. base.Slots(), Symbol];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMockMember(this);
}
