namespace CkLang.Compiler.Mir;

/// <summary>
/// The index, in the bytes a read of a directory's entries wrote, of the first byte of the name of the entry whose record
/// starts at index <see cref="Record"/>; the name ends at a 0 byte. The target lays the record out.
/// </summary>
public sealed record MirEntryName(MirOperand Record) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitEntryName(this);
}
