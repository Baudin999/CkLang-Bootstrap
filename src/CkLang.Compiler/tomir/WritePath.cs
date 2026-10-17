using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// What a write collects on the path to its place: each slot, the list it lies in and its index, outermost first, so the
/// write grows each list after; and <paramref name="Later"/>, the expressions that run after the index read now, which
/// it is kept from should they write.
/// </summary>
public sealed record WritePath(IReadOnlyList<HirExpression> Later, List<(StoredList List, MirOperand At)> Slots)
{
    /// <summary>The path to the list of a slot whose index is <paramref name="index"/>: it runs after the list's own indexes.</summary>
    public WritePath Before(HirExpression index) => this with { Later = [index, .. Later] };
}
