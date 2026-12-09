namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A name a construct may bind to one slot of a list where it lies, so a write of it writes that slot in place: the
/// element of a `mut for`, or the slot a `mut match` binds as `Some(slot)`.
/// </summary>
public interface IHirElement
{
    /// <summary>
    /// The name the list it lies in is rooted in, out to the outermost list: the name a write of it writes. Null for a
    /// name bound to a copy, as a plain `for` and a plain `match` bind. The checker writes it.
    /// </summary>
    public Slot<HirName?> LiesIn { get; }
}
