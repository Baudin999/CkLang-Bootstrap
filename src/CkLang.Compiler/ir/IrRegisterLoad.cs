using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>The register <see cref="Into"/> takes the scalar of <see cref="Format"/> at <see cref="From"/>, extended to the word as its format says.</summary>
public sealed record IrRegisterLoad(IntegerFormat Format, IrMachineOperand.Memory From, IrWordRegister Into) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitRegisterLoad(this);
}
