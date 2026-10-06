namespace CkLang.Compiler.Ir;

/// <summary>One method per instruction, so a new instruction is a compile error in every emitter until it handles it.</summary>
public interface IIrInstructionVisitor
{
    void VisitConst(IrConst constant);

    void VisitCopy(IrCopy copy);

    void VisitAdd(IrAdd add);

    void VisitLess(IrLess less);
}
