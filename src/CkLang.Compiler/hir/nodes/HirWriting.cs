using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A statement that writes a place in place: a write, an update of fields or an append. Written `target = value`, it
/// keeps its `=`, and written as a method call, `xs.clear(2);`, the call's `.`: only an imperative region holds either.
/// </summary>
public abstract class HirWriting(HirSpan span, Token? assigned, HirExpression target) : HirStatement(span)
{
    /// <summary>The `=` of `target = value`, the `.` of a method call written as a statement, or null for `mut target with value`.</summary>
    public Token? Assigned { get; } = assigned;

    /// <summary>The place written: a name, a field or a list slot.</summary>
    public HirExpression Target { get; } = target;

    /// <summary>
    /// The name the write writes: the place's root, or, when that root is the element a `mut for` walks, the name the list
    /// it walks is rooted in. The checker writes it.
    /// </summary>
    public Slot<HirName> Root { get; } = Slot<HirName>.Abandonable(HirPass.Check, null!);

    protected override IEnumerable<IHirSlot> Slots() => [Root];
}
