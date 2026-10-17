using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>The blocks a terminator may go on to.</summary>
public sealed class Successors : IMirTerminatorVisitor<IEnumerable<MirBlockId>>
{
    public IEnumerable<MirBlockId> VisitGoto(MirGoto jump) => [jump.Target];

    public IEnumerable<MirBlockId> VisitBranch(MirBranch branch) => [branch.Then, branch.Else];

    public IEnumerable<MirBlockId> VisitReturn(MirReturn ret) => [];

    public IEnumerable<MirBlockId> VisitRaise(MirRaise raise) => [];

    public IEnumerable<MirBlockId> VisitCall(MirCall call) => [call.Return];
}
