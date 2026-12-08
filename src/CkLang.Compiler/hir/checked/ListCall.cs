using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A call that is one of the Floor leaves of every list, on <paramref name="List"/>: its slots, known at compile time;
/// its first empty slot; the list with its slots emptied, all or one; or its bytes before its first empty slot written to stdout,
/// when it is a list of bytes. `Floor::slots&lt;T, n&gt;(c)` is the leaf itself, and
/// `xs.len()` reaches it in place, through the method the stdlib's impl of `Collection` gives every list. A clear
/// empties every slot, or the one slot <paramref name="Slot"/> when it has one, as `xs.clear(i)` does; reached in place,
/// it is the value of the write `mut xs with xs.clear();`, which empties xs where it lies.
/// </summary>
public sealed record ListCall(ListMethod Method, HirExpression List, HirExpression? Slot = null);

/// <summary>The Floor leaves of every list.</summary>
public enum ListMethod
{
    Len,
    Pos,
    Clear,
    Stdout,
}
