using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `StdioConsole::mock.lines`: a test's read of one field of the state of a module's mock. The builder leaves the
/// names as written, and the resolver writes the field they name.
/// </summary>
public sealed class HirMockRead(HirSpan span, Token module, Token field) : HirExpression(span)
{
    /// <summary>The module whose mock it reads.</summary>
    public Token Module { get; } = module;

    /// <summary>The field of the mock's state it reads.</summary>
    public Token Field { get; } = field;

    /// <summary>The field it reads. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Field, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMockRead(this);
}
