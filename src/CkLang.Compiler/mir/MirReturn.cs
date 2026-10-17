namespace CkLang.Compiler.Mir;

/// <summary>
/// Return the value of an operand to the caller, or no word, null, from a function whose result went through the
/// pointer its caller passed.
/// </summary>
public sealed record MirReturn(MirOperand? Value) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitReturn(this);
}
