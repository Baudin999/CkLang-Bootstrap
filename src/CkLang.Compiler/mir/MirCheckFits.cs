namespace CkLang.Compiler.Mir;

/// <summary>Holds the value <see cref="Value"/> to the claim <see cref="Fits"/>. It changes nothing.</summary>
public sealed record MirCheckFits(MirOperand Value, MirFits Fits) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckFits(this);
}
