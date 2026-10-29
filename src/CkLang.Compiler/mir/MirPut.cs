namespace CkLang.Compiler.Mir;

/// <summary>`target = value`: the scalar place takes the value, as its type stores it.</summary>
public sealed record MirPut(MirPlace Target, MirOperand Value) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitPut(this);
}
