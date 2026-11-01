using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `mut place with value;`, a write in place of a name, a field or a list slot. A method call written as a statement,
/// `xs.clear(2);`, is the write of its receiver with the call, <see cref="Called"/>.
/// </summary>
public sealed class HirWrite(HirSpan span, Token? assigned, HirExpression target, HirExpression value, bool called = false) : HirWriting(span, assigned, target)
{
    public HirExpression Value { get; } = value;

    /// <summary>Whether the source writes it as a call of a method on its target, `xs.clear(2);`, and the value is that call.</summary>
    public bool Called { get; } = called;

    protected override IEnumerable<HirNode?> Parts() => [Target, Value];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitWrite(this);
}
