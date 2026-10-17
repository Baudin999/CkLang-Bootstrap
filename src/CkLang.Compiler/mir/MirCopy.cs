namespace CkLang.Compiler.Mir;

/// <summary>
/// The <see cref="Size"/> bytes at <see cref="To"/> made equal to those at <see cref="From"/>. A value of a fixed layout,
/// as a record or a data value is, copies them all as they lie. A list gives <see cref="Count"/>, the scalar of its live
/// length: <see cref="Head"/> bytes and <see cref="Stride"/> more for each count are copied, so no copy reads past what the
/// source holds, and the rest of the <see cref="Size"/> is zeroed, as the source's slots past its live length are. The two
/// never overlap unless they are the same bytes.
/// </summary>
public sealed record MirCopy(MirLocation From, MirLocation To, int Size, MirPlace? Count = null, int Stride = 0, int Head = 0) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCopy(this);
}
