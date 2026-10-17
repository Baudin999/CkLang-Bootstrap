using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A statement that writes a place in place: a write, an update of fields or an append. Written `target = value`, it
/// keeps its `=`, which only an imperative region holds.
/// </summary>
public abstract class HirWriting(HirSpan span, Token? assigned, HirExpression target) : HirStatement(span)
{
    /// <summary>The `=` of `target = value`, or null for `mut target with value`.</summary>
    public Token? Assigned { get; } = assigned;

    /// <summary>The place written: a name, a field or a list slot.</summary>
    public HirExpression Target { get; } = target;
}
