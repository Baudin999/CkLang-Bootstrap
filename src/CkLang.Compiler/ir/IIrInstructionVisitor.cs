namespace CkLang.Compiler.Ir;

/// <summary>One method per instruction, so a new instruction is a compile error in every emitter until it handles it.</summary>
public interface IIrInstructionVisitor
{
    void VisitStore(IrStore store);

    void VisitLeaf(IrLeaf leaf);

    void VisitNarrow(IrNarrow narrow);

    void VisitLoad(IrLoad load);

    void VisitPut(IrPut put);

    void VisitCopy(IrCopy copy);

    void VisitCheckRead(IrCheckRead check);

    void VisitCheckWrite(IrCheckWrite check);

    void VisitReserveWrite(IrReserveWrite reserve);

    void VisitAddress(IrAddress address);
}
