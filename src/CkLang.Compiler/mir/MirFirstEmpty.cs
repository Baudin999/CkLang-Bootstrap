namespace CkLang.Compiler.Mir;

/// <summary>
/// `xs.pos()`: the first empty slot of the list at <see cref="List"/>, where an append writes, or its capacity when
/// every slot is filled, an Int from 0 to the capacity.
/// </summary>
public sealed record MirFirstEmpty(MirPlace List) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitFirstEmpty(this);
}
