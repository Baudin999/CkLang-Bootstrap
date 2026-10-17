namespace CkLang.Compiler.Mir;

/// <summary>`target = value`: the place takes the low bits of the value, as many as its format says.</summary>
public sealed record MirPut(MirPlace Target, MirOperand Value) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitPut(this);
}
