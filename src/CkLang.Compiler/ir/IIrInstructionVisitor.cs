namespace CkLang.Compiler.Ir;

/// <summary>One method per instruction, so a new instruction is a compile error in every emitter until it handles it.</summary>
public interface IIrInstructionVisitor
{
    void VisitConst(IrConst constant);

    void VisitLoad(IrLoad load);

    void VisitStore(IrStore store);

    void VisitStoreConst(IrStoreConst store);

    void VisitCopy(IrCopy copy);

    void VisitLeaf(IrLeaf leaf);

    void VisitNarrow(IrNarrow narrow);

    void VisitCheckRead(IrCheckRead check);

    void VisitReserveWrite(IrReserveWrite reserve);
}
