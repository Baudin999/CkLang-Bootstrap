using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `cvttss2si` or `cvttsd2si`: writes the integer the float of <see cref="Format"/> in the register <see cref="From"/>
/// rounds to toward 0 into the word slot <see cref="Target"/>, as a signed word. The word equals the float only when the
/// float is integral and lies inside the word, which the steps before it see to.
/// </summary>
public sealed record IrFloatToWord(FloatFormat Format, IrSlot Target, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatToWord(this);
}
