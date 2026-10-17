using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `mut place with { a: x, b: y };`, a write in place of those fields of a record: every value runs, in source order,
/// before any field is written, and then each field is written in source order. It is never a copy of the place.
/// </summary>
public sealed class HirUpdate(HirSpan span, Token? assigned, HirExpression target, IReadOnlyList<HirFieldValue> fields)
    : HirWriting(span, assigned, target)
{
    public IReadOnlyList<HirFieldValue> Fields { get; } = fields;

    protected override IEnumerable<HirNode?> Parts() => [Target, .. Fields];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitUpdate(this);
}
