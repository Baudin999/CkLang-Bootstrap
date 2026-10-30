using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `movd` or `movq`: writes the bits of a float of <see cref="Format"/> the float register <see cref="From"/> holds,
/// as many as the format has, into the word slot <see cref="Target"/>, the word's bits above them clear. A compare
/// leaves all of them set where it holds and none where it fails, so the word is then not 0 exactly where it holds.
/// </summary>
public sealed record IrFloatBits(FloatFormat Format, IrSlot Target, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatBits(this);
}
