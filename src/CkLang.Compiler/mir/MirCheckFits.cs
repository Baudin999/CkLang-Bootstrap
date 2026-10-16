using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Mir;

/// <summary>Raises <c>RaiseKind.IntegerOverflow</c> unless the value is one <see cref="Type"/> holds.</summary>
public sealed record MirCheckFits(MirOperand Value, IntegerType Type) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckFits(this);
}
