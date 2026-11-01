namespace CkLang.Compiler.Mir;

/// <summary>
/// The occupancy bit of slot <see cref="Slot"/>, a word a local holds or a constant, of the list at <see cref="List"/>
/// set when <see cref="Filled"/> and cleared else: a write of the slot fills it, and `xs.clear(i)` empties it. A
/// <see cref="MirCheckBound"/> before it keeps the slot inside the capacity.
/// </summary>
public sealed record MirMark(MirPlace List, MirOperand Slot, bool Filled) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitMark(this);
}
