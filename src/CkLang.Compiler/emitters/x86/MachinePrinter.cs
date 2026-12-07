using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Prints each line of the machine's code as one line of assembly: an instruction by its mnemonic and its operands, a
/// jump or a `set` by its condition, a call by its quoted symbol, a static object by its quoted symbol from %rip, and a
/// code point by its label from <paramref name="labels"/>. It decides nothing.
/// </summary>
public sealed class MachinePrinter(AsmWriter writer, FunctionLabels labels) : IIrMachineVisitor
{
    private static readonly IReadOnlyDictionary<IrOpcode, string> Mnemonics = new Dictionary<IrOpcode, string>
    {
        [IrOpcode.Mov] = "mov", [IrOpcode.Movq] = "movq", [IrOpcode.Movl] = "movl", [IrOpcode.Movw] = "movw", [IrOpcode.Movb] = "movb",
        [IrOpcode.Movabs] = "movabs", [IrOpcode.Movslq] = "movslq", [IrOpcode.Movswq] = "movswq", [IrOpcode.Movzwq] = "movzwq",
        [IrOpcode.Movsbq] = "movsbq", [IrOpcode.Movzbq] = "movzbq", [IrOpcode.Lea] = "lea", [IrOpcode.Add] = "add", [IrOpcode.Sub] = "sub",
        [IrOpcode.Imul] = "imul", [IrOpcode.Mul] = "mul", [IrOpcode.Idiv] = "idiv", [IrOpcode.Div] = "div", [IrOpcode.Cqo] = "cqo",
        [IrOpcode.Neg] = "neg", [IrOpcode.Not] = "not", [IrOpcode.And] = "and", [IrOpcode.Or] = "or", [IrOpcode.Xor] = "xor",
        [IrOpcode.Andb] = "andb", [IrOpcode.Orb] = "orb", [IrOpcode.Shl] = "shl", [IrOpcode.Sar] = "sar", [IrOpcode.Shr] = "shr",
        [IrOpcode.Tzcnt] = "tzcnt", [IrOpcode.Cmp] = "cmp", [IrOpcode.Cmpq] = "cmpq", [IrOpcode.Test] = "test", [IrOpcode.Push] = "push",
        [IrOpcode.Pop] = "pop", [IrOpcode.Ret] = "ret", [IrOpcode.Hlt] = "hlt", [IrOpcode.Movsq] = "movsq", [IrOpcode.Movsl] = "movsl",
        [IrOpcode.Movsw] = "movsw", [IrOpcode.Movsb] = "movsb", [IrOpcode.Stosq] = "stosq", [IrOpcode.Stosl] = "stosl",
        [IrOpcode.Stosw] = "stosw", [IrOpcode.Stosb] = "stosb", [IrOpcode.RepMovsq] = "rep movsq", [IrOpcode.RepStosq] = "rep stosq",
        [IrOpcode.Movss] = "movss", [IrOpcode.Addss] = "addss", [IrOpcode.Subss] = "subss", [IrOpcode.Mulss] = "mulss",
        [IrOpcode.Divss] = "divss", [IrOpcode.Cmpeqss] = "cmpeqss", [IrOpcode.Cmpneqss] = "cmpneqss", [IrOpcode.Cmpltss] = "cmpltss",
        [IrOpcode.Cmpless] = "cmpless", [IrOpcode.Xorps] = "xorps", [IrOpcode.Cvtsi2ssq] = "cvtsi2ssq", [IrOpcode.Movd] = "movd",
        [IrOpcode.Sqrtss] = "sqrtss", [IrOpcode.Roundss] = "roundss", [IrOpcode.Ucomiss] = "ucomiss", [IrOpcode.Cvttss2si] = "cvttss2si",
        [IrOpcode.Movsd] = "movsd", [IrOpcode.Addsd] = "addsd", [IrOpcode.Subsd] = "subsd", [IrOpcode.Mulsd] = "mulsd",
        [IrOpcode.Divsd] = "divsd", [IrOpcode.Cmpeqsd] = "cmpeqsd", [IrOpcode.Cmpneqsd] = "cmpneqsd", [IrOpcode.Cmpltsd] = "cmpltsd",
        [IrOpcode.Cmplesd] = "cmplesd", [IrOpcode.Xorpd] = "xorpd", [IrOpcode.Cvtsi2sdq] = "cvtsi2sdq", [IrOpcode.Sqrtsd] = "sqrtsd",
        [IrOpcode.Roundsd] = "roundsd", [IrOpcode.Ucomisd] = "ucomisd", [IrOpcode.Cvttsd2si] = "cvttsd2si", [IrOpcode.Cvtss2sd] = "cvtss2sd",
    };

    /// <summary>The condition code of each condition, which ends the mnemonic of a jump or a `set` on it.</summary>
    private static readonly IReadOnlyDictionary<IrCondition, string> Codes = new Dictionary<IrCondition, string>
    {
        [IrCondition.Equal] = "e", [IrCondition.NotEqual] = "ne", [IrCondition.Less] = "l", [IrCondition.LessOrEqual] = "le",
        [IrCondition.Greater] = "g", [IrCondition.GreaterOrEqual] = "ge", [IrCondition.Below] = "b", [IrCondition.BelowOrEqual] = "be",
        [IrCondition.Above] = "a", [IrCondition.AboveOrEqual] = "ae", [IrCondition.Overflow] = "o", [IrCondition.Carry] = "c",
    };

    public void VisitOp(IrMachine.Op op) => writer.Op(Mnemonics[op.Opcode], [.. op.Operands.Select(Operand)]);

    public void VisitJump(IrMachine.Jump jump)
    {
        if (jump.When is not { } when)
        {
            writer.Op("jmp", labels.Of(jump.To));
            return;
        }

        writer.Op("j" + Codes[when], labels.Of(jump.To));
    }

    public void VisitSet(IrMachine.Set set) => writer.Op("set" + Codes[set.When], Operand(set.Into));

    public void VisitCall(IrMachine.Call call) => writer.Op("call", Quoted(call.Symbol));

    public void VisitPoint(IrMachine.Point point) => writer.Label(labels.Of(point.Label));

    private string Operand(IrMachineOperand operand) => operand switch
    {
        IrMachineOperand.Register register => Registers.Named(register.Name, register.Bits),
        IrMachineOperand.Memory memory => Memory(memory),
        IrMachineOperand.Immediate immediate => AsmWriter.Immediate(immediate.Value),
        IrMachineOperand.Static data => $"{Quoted(data.Symbol)}({Rip})",
        _ => throw new InvalidOperationException($"compiler bug: {operand} is no operand of the machine"),
    };

    /// <summary>`offset(base)`, or `offset(base,index,scale)` with an index.</summary>
    private static string Memory(IrMachineOperand.Memory memory)
    {
        var register = Registers.Quad(memory.Base);
        if (memory.Index is not { } index)
        {
            return AsmWriter.Memory(memory.Offset, register);
        }

        return AsmWriter.Indexed(memory.Offset, register, Registers.Quad(index), memory.Scale);
    }
}
