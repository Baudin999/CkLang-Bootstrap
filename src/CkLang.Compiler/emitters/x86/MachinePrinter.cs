using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Prints each line of the machine's code as one line of assembly: an instruction by its mnemonic and its operands, a
/// jump or a `set` by its condition, a call by its quoted symbol, and a code point by its label from
/// <paramref name="labels"/>. A float constant is kept in <paramref name="constants"/>, which prints it beside the
/// code. It decides nothing.
/// </summary>
public sealed class MachinePrinter(AsmWriter writer, FunctionLabels labels, FloatConstants constants) : IIrMachineVisitor
{
    private static readonly IReadOnlyDictionary<IrOpcode, string> Mnemonics = new Dictionary<IrOpcode, string>
    {
        [IrOpcode.Mov] = Mov, [IrOpcode.Movq] = Movq, [IrOpcode.Movl] = Movl, [IrOpcode.Movw] = Movw, [IrOpcode.Movb] = Movb,
        [IrOpcode.Movabs] = Movabs, [IrOpcode.Movslq] = Movslq, [IrOpcode.Movswq] = Movswq, [IrOpcode.Movzwq] = Movzwq,
        [IrOpcode.Movsbq] = Movsbq, [IrOpcode.Movzbq] = Movzbq, [IrOpcode.Lea] = Lea, [IrOpcode.Add] = Add, [IrOpcode.Sub] = Sub,
        [IrOpcode.Imul] = Imul, [IrOpcode.Mul] = Mul, [IrOpcode.Idiv] = Idiv, [IrOpcode.Div] = Div, [IrOpcode.Cqo] = Cqo,
        [IrOpcode.Neg] = Neg, [IrOpcode.Not] = Not, [IrOpcode.And] = And, [IrOpcode.Or] = Or, [IrOpcode.Xor] = Xor,
        [IrOpcode.Andb] = Andb, [IrOpcode.Orb] = Orb, [IrOpcode.Shl] = Shl, [IrOpcode.Sar] = Sar, [IrOpcode.Shr] = Shr,
        [IrOpcode.Tzcnt] = Tzcnt, [IrOpcode.Cmp] = Cmp, [IrOpcode.Cmpq] = Cmpq, [IrOpcode.Test] = Test, [IrOpcode.Push] = Push,
        [IrOpcode.Pop] = Pop, [IrOpcode.Ret] = Ret, [IrOpcode.Hlt] = Hlt, [IrOpcode.Movsq] = Movsq, [IrOpcode.Movsl] = Movsl,
        [IrOpcode.Movsw] = Movsw, [IrOpcode.Movsb] = Movsb, [IrOpcode.Stosq] = Stosq, [IrOpcode.Stosl] = Stosl,
        [IrOpcode.Stosw] = Stosw, [IrOpcode.Stosb] = Stosb, [IrOpcode.RepMovsq] = $"{Rep} {Movsq}", [IrOpcode.RepStosq] = $"{Rep} {Stosq}",
        [IrOpcode.Movss] = Movss, [IrOpcode.Addss] = Addss, [IrOpcode.Subss] = Subss, [IrOpcode.Mulss] = Mulss,
        [IrOpcode.Divss] = Divss, [IrOpcode.Cmpeqss] = Cmpeqss, [IrOpcode.Cmpneqss] = Cmpneqss, [IrOpcode.Cmpltss] = Cmpltss,
        [IrOpcode.Cmpless] = Cmpless, [IrOpcode.Xorps] = Xorps, [IrOpcode.Cvtsi2ssq] = Cvtsi2ssq, [IrOpcode.Movd] = Movd,
        [IrOpcode.Sqrtss] = Sqrtss, [IrOpcode.Roundss] = Roundss, [IrOpcode.Ucomiss] = Ucomiss, [IrOpcode.Cvttss2si] = Cvttss2si,
        [IrOpcode.Movsd] = Movsd, [IrOpcode.Addsd] = Addsd, [IrOpcode.Subsd] = Subsd, [IrOpcode.Mulsd] = Mulsd,
        [IrOpcode.Divsd] = Divsd, [IrOpcode.Cmpeqsd] = Cmpeqsd, [IrOpcode.Cmpneqsd] = Cmpneqsd, [IrOpcode.Cmpltsd] = Cmpltsd,
        [IrOpcode.Cmplesd] = Cmplesd, [IrOpcode.Xorpd] = Xorpd, [IrOpcode.Cvtsi2sdq] = Cvtsi2sdq, [IrOpcode.Sqrtsd] = Sqrtsd,
        [IrOpcode.Roundsd] = Roundsd, [IrOpcode.Ucomisd] = Ucomisd, [IrOpcode.Cvttsd2si] = Cvttsd2si, [IrOpcode.Cvtss2sd] = Cvtss2sd,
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
            writer.Op(Jmp, labels.Of(jump.To));
            return;
        }

        writer.Op(Jump + Codes[when], labels.Of(jump.To));
    }

    public void VisitSet(IrMachine.Set set) => writer.Op(Set + Codes[set.When], Operand(set.Into));

    public void VisitCall(IrMachine.Call call) => writer.Op(Call, Quoted(call.Symbol));

    public void VisitPoint(IrMachine.Point point) => writer.Label(labels.Of(point.Label));

    private string Operand(IrMachineOperand operand) => operand switch
    {
        IrMachineOperand.Register register => Registers.Named(register.Name, register.Bits),
        IrMachineOperand.Memory memory => Memory(memory),
        IrMachineOperand.Immediate immediate => AsmWriter.Immediate(immediate.Value),
        IrMachineOperand.Static symbol => FromRip(symbol.Symbol),
        IrMachineOperand.Log log => FromRip(labels.Of(log.Label)),
        IrMachineOperand.FloatConstant constant => FromRip(constants.Label(constant.Bits)),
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

    /// <summary>The memory at <paramref name="label"/>, addressed from the instruction pointer.</summary>
    private static string FromRip(string label) => $"{label}({Rip})";
}
