using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>Raises <see cref="RaiseKind.IntegerOverflow"/> unless the value lies from <see cref="Min"/> to <see cref="Max"/>.</summary>
public sealed record MirCheckFits(MirOperand Value, long Min, long Max) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckFits(this);
}
