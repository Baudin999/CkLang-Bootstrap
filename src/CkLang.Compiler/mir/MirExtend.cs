namespace CkLang.Compiler.Mir;

/// <summary>
/// The live length at <see cref="Length"/> set to <see cref="From"/> plus <see cref="Count"/>, once an append read the
/// live length into <see cref="From"/> and wrote <see cref="Count"/> elements past it. A <see cref="MirCheckBound"/>
/// before it keeps the sum inside the capacity.
/// </summary>
public sealed record MirExtend(MirOperand From, int Count, MirPlace Length) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitExtend(this);
}
