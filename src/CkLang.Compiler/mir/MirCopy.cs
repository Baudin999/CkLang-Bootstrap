namespace CkLang.Compiler.Mir;

/// <summary>
/// The bytes at <see cref="From"/> copied to <see cref="To"/> as they lie: <see cref="Size"/> of them, and
/// <see cref="Stride"/> more for each count the scalar at <see cref="Count"/> holds when one is given. A value of a fixed
/// layout, as a record or a data value is, copies its whole layout; a list copies its live length and the elements below
/// it, so no copy runs past what the source holds. The two never overlap unless they are the same bytes.
/// </summary>
public sealed record MirCopy(MirLocation From, MirLocation To, int Size, MirPlace? Count = null, int Stride = 0) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCopy(this);
}
