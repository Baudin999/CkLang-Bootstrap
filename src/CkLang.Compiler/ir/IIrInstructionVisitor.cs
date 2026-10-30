namespace CkLang.Compiler.Ir;

/// <summary>One method per instruction, so a new instruction is a compile error in every emitter until it handles it.</summary>
public interface IIrInstructionVisitor
{
    void VisitStore(IrStore store);

    void VisitLeaf(IrLeaf leaf);

    void VisitCheckFits(IrCheckFits check);

    void VisitLoad(IrLoad load);

    void VisitPut(IrPut put);

    void VisitCopy(IrCopy copy);

    void VisitZero(IrZero zero);

    void VisitCheckBound(IrCheckBound check);

    void VisitGrow(IrGrow grow);

    void VisitExtend(IrExtend extend);

    void VisitAddress(IrAddress address);
}
