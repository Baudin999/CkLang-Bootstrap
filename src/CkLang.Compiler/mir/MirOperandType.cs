using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The type of the value an operand reads, by the <paramref name="locals"/> of its function: a read's local's, a
/// constant's own, a load's place's, a closure's own.
/// </summary>
public sealed class MirOperandType(IReadOnlyList<MirLocalDeclaration> locals) : IMirOperandVisitor<TypeId>
{
    public TypeId VisitRead(MirRead read) => locals[read.Local.Index].Type;

    public TypeId VisitConstant(MirConstant constant) => constant.Type;

    public TypeId VisitLoaded(MirLoaded loaded) => loaded.Place.Type;

    public TypeId VisitClosure(MirClosure closure) => closure.Type;
}
