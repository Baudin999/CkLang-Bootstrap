namespace CkLang.Compiler.Ir;

/// <summary>One method per instruction, so a new instruction is a compile error in every pass over LIR until it handles it.</summary>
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

    void VisitMark(IrMark mark);

    void VisitTestBit(IrTestBit test);

    void VisitFirstClear(IrFirstClear first);

    void VisitAddress(IrAddress address);

    void VisitStaticAddress(IrStaticAddress address);

    void VisitFloatLoad(IrFloatLoad load);

    void VisitFloatStore(IrFloatStore store);

    void VisitFloatPut(IrFloatPut put);

    void VisitFloatPass(IrFloatPass pass);

    void VisitFloatLeaf(IrFloatLeaf leaf);

    void VisitFloatNegate(IrFloatNegate negate);

    void VisitFloatConvert(IrFloatConvert convert);

    void VisitFloatBits(IrFloatBits bits);

    void VisitFloatWiden(IrFloatWiden widen);

    void VisitFloatUnary(IrFloatUnary unary);

    void VisitFloatCombine(IrFloatCombine combine);

    void VisitFloatCheckRange(IrFloatCheckRange check);

    void VisitFloatToWord(IrFloatToWord convert);
}
