namespace CkLang.Compiler.Mir;

/// <summary>The scalar at a place, extended to a word as its format says.</summary>
public sealed record MirLoad(MirPlace Source) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitLoad(this);
}
