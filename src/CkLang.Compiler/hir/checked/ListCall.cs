using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A call of a method every list has, which no impl gives it, on <paramref name="List"/>: `xs.len()`, its slots, known
/// at compile time; `xs.pos()`, its first empty slot; or `xs.clear()` and `xs.clear(i)`, which empty every slot or slot
/// i, and are the value of the write `mut xs with xs.clear();` alone.
/// </summary>
public sealed record ListCall(ListMethod Method, HirExpression List);

/// <summary>The methods every list has.</summary>
public enum ListMethod
{
    Len,
    Pos,
    Clear,
}
