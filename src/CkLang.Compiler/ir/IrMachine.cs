using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// One line of code as the machine runs it, which the lowering into LIR selects once every slot has its register or its
/// home: an instruction over its operands, a jump, a `set` of a condition, a call, or a code point, which names the
/// address of the line after it and takes no byte of the code. The cases are closed.
/// </summary>
public abstract record IrMachine
{
    private IrMachine()
    {
    }

    /// <summary>The source of the instruction, terminator or block the line is selected from, or of its function for its frame's entry. A raise stub's lines have no source place: the field is the default.</summary>
    public SourceId Source { get; init; }

    public abstract void Accept(IIrMachineVisitor visitor);

    /// <summary>The instruction <see cref="Opcode"/> over <see cref="Operands"/>, the sources first and the destination last.</summary>
    public sealed record Op(IrOpcode Opcode, IReadOnlyList<IrMachineOperand> Operands) : IrMachine
    {
        public override void Accept(IIrMachineVisitor visitor) => visitor.VisitOp(this);
    }

    /// <summary>A jump to <see cref="To"/> when the flags hold <see cref="When"/>, or always when it is null.</summary>
    public sealed record Jump(IrCondition? When, IrDestination To) : IrMachine
    {
        public override void Accept(IIrMachineVisitor visitor) => visitor.VisitJump(this);
    }

    /// <summary>The byte <see cref="Into"/> becomes 1 when the flags hold <see cref="When"/>, and 0 else.</summary>
    public sealed record Set(IrCondition When, IrMachineOperand Into) : IrMachine
    {
        public override void Accept(IIrMachineVisitor visitor) => visitor.VisitSet(this);
    }

    /// <summary>A call of the function <see cref="Symbol"/>, of the program or of the crt.</summary>
    public sealed record Call(string Symbol) : IrMachine
    {
        public override void Accept(IIrMachineVisitor visitor) => visitor.VisitCall(this);
    }

    /// <summary>The code point <see cref="Label"/>: a block's start, the function's entry, a return's, or a point a jump of a selection goes to.</summary>
    public sealed record Point(IrLabel Label) : IrMachine
    {
        public override void Accept(IIrMachineVisitor visitor) => visitor.VisitPoint(this);
    }
}
