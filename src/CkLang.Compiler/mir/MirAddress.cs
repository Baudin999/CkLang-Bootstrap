namespace CkLang.Compiler.Mir;

/// <summary>The address the value at <see cref="Of"/> starts at, as a word: what a call passes for a value stored in bytes.</summary>
public sealed record MirAddress(MirLocation Of) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitAddress(this);
}
