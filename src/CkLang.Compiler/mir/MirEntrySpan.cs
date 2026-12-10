namespace CkLang.Compiler.Mir;

/// <summary>
/// The bytes the entry of a directory whose record starts at <see cref="Record"/> takes, as a read of the directory's
/// entries lays them out one after another: where the next record starts, past this one. The target lays the record out.
/// </summary>
public sealed record MirEntrySpan(MirPlace Record) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitEntrySpan(this);
}
