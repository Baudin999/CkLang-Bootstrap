namespace CkLang.Compiler.Mir;

/// <summary>
/// The occupancy bits of the list at <see cref="List"/> set so that its first <see cref="Count"/> slots are filled and
/// every other is empty: a literal of that many elements fills them, and `xs.clear()` and a comprehension's start
/// empty them all, at 0. The slots keep their bytes.
/// </summary>
public sealed record MirOccupy(MirPlace List, int Count) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitOccupy(this);
}
