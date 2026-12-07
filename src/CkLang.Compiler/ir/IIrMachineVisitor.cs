namespace CkLang.Compiler.Ir;

/// <summary>One method per line of the machine's code, so a new one is a compile error in every emitter until it prints it.</summary>
public interface IIrMachineVisitor
{
    void VisitOp(IrMachine.Op op);

    void VisitJump(IrMachine.Jump jump);

    void VisitSet(IrMachine.Set set);

    void VisitCall(IrMachine.Call call);

    void VisitPoint(IrMachine.Point point);
}
