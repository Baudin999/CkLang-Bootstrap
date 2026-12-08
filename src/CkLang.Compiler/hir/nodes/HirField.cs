using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `target.name`, a read of one record field, or the method a call names on a value, with the type arguments it writes
/// after the name, as `cut&lt;3&gt;` of `s.cut&lt;3&gt;()`.
/// </summary>
public sealed class HirField(HirSpan span, HirExpression target, Token name, IReadOnlyList<HirTypeArgument>? arguments = null) : HirExpression(span)
{
    public HirExpression Target { get; } = target;

    public Token Name { get; } = name;

    /// <summary>The type arguments a method's call writes after its name, or null when it writes none.</summary>
    public IReadOnlyList<HirTypeArgument>? Arguments { get; } = arguments;

    /// <summary>The field or method its name refers to, open where the value's type settles it. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>The one variant a data value is read through, which the tests around leave it, or null. The checker writes it.</summary>
    public Slot<CheckedRecord?> Through { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Target, .. Arguments ?? []];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol, Through];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitField(this);
}
