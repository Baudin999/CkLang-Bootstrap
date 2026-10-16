namespace CkLang.Compiler.Mir;

/// <summary>The value a local holds.</summary>
public sealed record MirRead(MirLocal Local) : MirOperand
{
    public override T Accept<T>(IMirOperandVisitor<T> visitor) => visitor.VisitRead(this);
}
