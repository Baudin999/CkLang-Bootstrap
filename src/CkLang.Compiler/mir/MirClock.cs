using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One call of the machine's monotonic clock on the time at the address <see cref="Time"/> holds, then on at
/// <see cref="Return"/>. <see cref="Operation"/> is the Floor leaf it is: `monotonic`, which writes the clock's time now
/// there, or `sleepUntil`, which waits until the clock reaches the time there. It writes no local of the function but
/// through that address, and the function's locals keep their values across it.
/// </summary>
public sealed record MirClock(FloorOperation Operation, MirOperand Time, MirBlockId Return) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitClock(this);
}
