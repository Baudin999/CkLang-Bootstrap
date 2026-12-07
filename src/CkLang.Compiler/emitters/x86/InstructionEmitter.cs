using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. A word that lives in a register is read and written there; any
/// other goes through %rax, a second operand through %rcx, and a place's index through %rdx. Every check jumps to the
/// label <paramref name="labels"/> gives the destination of its failure. A float instruction of LIR is the one SSE
/// instruction it names at its format, over the registers and operands it names, and an instruction over the word
/// registers LIR names is the one x86 instruction it names.
/// </summary>
public sealed class InstructionEmitter(EmitTarget target, FunctionLabels labels) : IIrInstructionVisitor
{
    /// <summary>The bits that pick a bit of a byte, and the shift that takes a bit's index to its byte's.</summary>
    private const int BitOfByte = Word.ByteBits - 1;
    private static readonly int ByteShift = BitOperations.Log2(Word.ByteBits);

    /// <summary>The string move of each width.</summary>
    private static readonly IReadOnlyDictionary<int, string> StringMoves = new Dictionary<int, string>
    {
        [Word.Bits] = Movsq, [IrTarget.LongBits] = Movsl, [IrTarget.ShortBits] = Movsw, [Word.ByteBits] = Movsb,
    };

    /// <summary>The string store of each width.</summary>
    private static readonly IReadOnlyDictionary<int, string> StringStores = new Dictionary<int, string>
    {
        [Word.Bits] = Stosq, [IrTarget.LongBits] = Stosl, [IrTarget.ShortBits] = Stosw, [Word.ByteBits] = Stosb,
    };

    /// <summary>The mnemonic of each operation over a word register.</summary>
    private static readonly IReadOnlyDictionary<IrArithmeticOperation, string> Arithmetic = new Dictionary<IrArithmeticOperation, string>
    {
        [IrArithmeticOperation.Add] = X86Names.Add, [IrArithmeticOperation.Compare] = Cmp, [IrArithmeticOperation.Xor] = Xor,
        [IrArithmeticOperation.Not] = Not, [IrArithmeticOperation.TrailingZeros] = Tzcnt,
    };

    private readonly LeafEmitter _leaves = new(target, labels);

    /// <summary>
    /// A target that lives in a register is loaded straight from the word; one at its home is stored as
    /// <see cref="EmitTarget.Store"/> stores a word.
    /// </summary>
    public void VisitStore(IrStore store)
    {
        if (target.Register(store.Target) is { } register)
        {
            target.Load(store.Value, register);
            return;
        }

        target.Store(store.Value, target.Slot(store.Target));
    }

    public void VisitLeaf(IrLeaf leaf) => _leaves.Emit(leaf);

    /// <summary>
    /// The word tested against 0 when it must not be 0, then compared with each bound it has, by the signed conditions
    /// for a signed word and the unsigned ones else. A word in memory is compared there; a constant goes through %rax,
    /// and a bound past 32 bits through %rcx.
    /// </summary>
    public void VisitCheckFits(IrCheckFits check)
    {
        var raise = labels.Of(check.Fails);
        var value = EmitTarget.Immediate(check.Value) is null ? target.Operand(check.Value, Rax) : target.InRegister(check.Value, Rax);
        if (check.NonZero)
        {
            if (value == Rax || target.Register(check.Value) is not null)
            {
                target.Writer.Op(Test, value, value);
            }
            else
            {
                target.Writer.Op(Cmpq, AsmWriter.Immediate(0), value);
            }

            target.Writer.Op(Je, raise);
        }

        if (check.Min is { } min)
        {
            target.Writer.Op(Cmpq, target.Operand(min, Rcx), value);
            target.Writer.Op(check.Signed ? Jl : Jb, raise);
        }

        if (check.Max is { } max)
        {
            target.Writer.Op(Cmpq, target.Operand(max, Rcx), value);
            target.Writer.Op(check.Signed ? Jg : Ja, raise);
        }
    }

    /// <summary>A target that lives in a register is loaded straight into it; one in memory through %rax.</summary>
    public void VisitLoad(IrLoad load)
    {
        var into = target.Into(load.Target);
        Registers.Load(target.Writer, load.From.Scalar, target.Place(load.From), into);
        target.Settle(into, load.Target);
    }

    /// <summary>A constant that fits 32 bits is stored as an immediate; any other word from its register, or through %rax.</summary>
    public void VisitPut(IrPut put)
    {
        var bits = put.Target.Scalar.Bits;
        if (EmitTarget.Immediate(put.Value) is { } immediate)
        {
            target.Writer.Op(Registers.Store(bits), immediate, target.Place(put.Target));
            return;
        }

        var source = target.InRegister(put.Value, Rax);
        target.Writer.Op(Mov, Registers.Named(source, bits), target.Place(put.Target));
    }

    /// <summary>The index, compared unsigned with the capacity, raises at or past it.</summary>
    public void VisitCheckBound(IrCheckBound check)
    {
        target.Writer.Op(Cmp, AsmWriter.Immediate(check.Capacity), target.InRegister(check.Index, Rax));
        target.Writer.Op(Jae, labels.Of(check.Fails));
    }

    /// <summary>
    /// A constant bit is one `or` or `and` of an immediate into its byte. Any other bit's byte address goes into %rdx, its
    /// index in the byte into %cl, and a byte with that one bit, or every other, from %eax is or'd or and'd into it.
    /// </summary>
    public void VisitMark(IrMark mark)
    {
        if (mark.Bit is IrOperand.Constant constant)
        {
            var (memory, bit) = ConstantBit(mark.Bits, constant.Bits);
            target.Writer.Op(mark.Filled ? Orb : Andb, AsmWriter.Immediate(mark.Filled ? 1 << bit : (sbyte)~(1 << bit)), memory);
            return;
        }

        ByteOfBit(mark.Bits, mark.Bit);
        target.Writer.Op(Mov, AsmWriter.Immediate(1), Eax);
        target.Writer.Op(Shl, Cl, Eax);
        if (!mark.Filled)
        {
            target.Writer.Op(Not, Eax);
        }

        target.Writer.Op(mark.Filled ? Or : And, Al, AsmWriter.Memory(0, Rdx));
    }

    /// <summary>The byte that holds the bit is loaded, shifted down by the bit's index in it, and the low bit kept.</summary>
    public void VisitTestBit(IrTestBit test)
    {
        ByteOfBit(test.Bits, test.Bit);
        var into = target.Into(test.Target);
        target.Writer.Op(Movzbq, AsmWriter.Memory(0, Rdx), into);
        target.Writer.Op(Shr, Cl, into);
        target.Writer.Op(And, AsmWriter.Immediate(1), into);
        target.Settle(into, test.Target);
    }

    /// <summary>The memory of the byte that holds constant bit <paramref name="bit"/> of the bits at <paramref name="bits"/>, and its index in that byte.</summary>
    private (string Memory, int Bit) ConstantBit(IrLocation bits, long bit) =>
        (target.Memory(bits with { Offset = bits.Offset + (int)(bit >> ByteShift) }), (int)(bit & BitOfByte));

    /// <summary>
    /// The address of the byte that holds bit <paramref name="bit"/>, a word, of the bits at <paramref name="bits"/> in
    /// %rdx, and the bit's index in that byte in %cl. The word is read before %rax is written.
    /// </summary>
    private void ByteOfBit(IrLocation bits, IrOperand bit)
    {
        var index = target.InRegister(bit, Rax);
        target.Writer.Op(Lea, target.Memory(bits), Rdx);
        target.Writer.Op(Mov, index, Rcx);
        target.Writer.Op(Shr, AsmWriter.Immediate(ByteShift), Rcx);
        target.Writer.Op(X86Names.Add, Rcx, Rdx);
        target.Writer.Op(Mov, index, Rcx);
        target.Writer.Op(And, AsmWriter.Immediate(BitOfByte), Ecx);
    }

    public void VisitFloatLoad(IrFloatLoad load) =>
        target.Writer.Op(FloatInstructions.Of(load.Format).Move, target.Float(load.From), Registers.Float(load.Into));

    public void VisitFloatStore(IrFloatStore store) =>
        target.Writer.Op(FloatInstructions.Of(store.Format).Move, Registers.Float(store.From), target.Slot(store.Target));

    public void VisitFloatPut(IrFloatPut put) => target.Writer.Op(FloatInstructions.Of(put.Format).Move, Registers.Float(put.From), target.Place(put.Target));

    public void VisitFloatPass(IrFloatPass pass) =>
        target.Writer.Op(FloatInstructions.Of(pass.Format).Move, Registers.Float(pass.From), AsmWriter.Memory(pass.Offset, Rsp));

    public void VisitFloatLeaf(IrFloatLeaf leaf) =>
        target.Writer.Op(FloatInstructions.Of(leaf.Format).Operations[leaf.Operation], target.Float(leaf.Right), Registers.Float(leaf.Into));

    public void VisitFloatNegate(IrFloatNegate negate) =>
        target.Writer.Op(FloatInstructions.Of(negate.Format).Negate, Registers.Float(negate.Sign), Registers.Float(negate.Into));

    public void VisitFloatConvert(IrFloatConvert convert) =>
        target.Writer.Op(FloatInstructions.Of(convert.Format).FromWord, target.Slot(convert.Word), Registers.Float(convert.Into));

    /// <summary>
    /// The float's bits go into the register of their width that the target lives in, or %rax, which clears the word's
    /// bits above them, and from there into the target.
    /// </summary>
    public void VisitFloatBits(IrFloatBits bits)
    {
        var into = target.Into(bits.Target);
        target.Writer.Op(FloatInstructions.Of(bits.Format).Bits, Registers.Float(bits.From), Registers.Named(into, bits.Format.Bits));
        target.Settle(into, bits.Target);
    }

    public void VisitFloatWiden(IrFloatWiden widen) => target.Writer.Op(Cvtss2sd, target.Float(widen.From), Registers.Float(widen.Into));

    /// <summary>The square root is `sqrtss` or `sqrtsd`; a rounding is `roundss` or `roundsd` with the immediate of its mode.</summary>
    public void VisitFloatUnary(IrFloatUnary unary)
    {
        var instructions = FloatInstructions.Of(unary.Format);
        var register = Registers.Float(unary.Into);
        if (unary.Operation == IrFloatUnaryOperation.SquareRoot)
        {
            target.Writer.Op(instructions.SquareRoot, register, register);
            return;
        }

        var mode = FloatInstructions.Mode(unary.Operation);
        target.Writer.Op(instructions.Round, AsmWriter.Immediate(mode), register, register);
    }

    public void VisitFloatCombine(IrFloatCombine combine) =>
        target.Writer.Op(FloatInstructions.Of(combine.Format).Operations[combine.Operation], Registers.Float(combine.Right), Registers.Float(combine.Into));

    /// <summary>
    /// `ucomiss` or `ucomisd` sets the carry when the float lies below the constant or either is a NaN, unordered, so
    /// one `jb` after the compare with the least catches both; past it, a `jae` after the compare with the bound
    /// catches a float at or above it.
    /// </summary>
    public void VisitFloatCheckRange(IrFloatCheckRange check)
    {
        var raise = labels.Of(check.Fails);
        var compare = FloatInstructions.Of(check.Format).Compare;
        var value = Registers.Float(check.Value);
        target.Writer.Op(compare, target.Float(check.Least), value);
        target.Writer.Op(Jb, raise);
        target.Writer.Op(compare, target.Float(check.Below), value);
        target.Writer.Op(Jae, raise);
    }

    /// <summary>The word goes into the register the target lives in, or %rax, and from there into the target.</summary>
    public void VisitFloatToWord(IrFloatToWord convert)
    {
        var into = target.Into(convert.Target);
        target.Writer.Op(FloatInstructions.Of(convert.Format).ToWord, Registers.Float(convert.From), into);
        target.Settle(into, convert.Target);
    }

    /// <summary>The address is computed in the register the target lives in, or in %rax.</summary>
    public void VisitAddress(IrAddress address)
    {
        var into = target.Into(address.Target);
        target.Writer.Op(Lea, target.Memory(address.Of), into);
        target.Settle(into, address.Target);
    }

    /// <summary>The address of the static object is computed from %rip, in the register the target lives in or in %rax.</summary>
    public void VisitStaticAddress(IrStaticAddress address)
    {
        var into = target.Into(address.Target);
        target.Writer.Op(Lea, $"{address.Symbol}({Rip})", into);
        target.Settle(into, address.Target);
    }

    public void VisitRegisterAddress(IrRegisterAddress address) => target.Writer.Op(Lea, target.Memory(address.Of), Registers.Quad(address.Into));

    /// <summary>An immediate stored into memory takes the `mov` that names its width; any other move names it by its register.</summary>
    public void VisitMove(IrMove move)
    {
        if (move is { From: IrMachineOperand.Immediate value, To: IrMachineOperand.Memory into })
        {
            target.Writer.Op(Registers.Store(move.Bits), AsmWriter.Immediate(value.Value), Operand(into, move.Bits));
            return;
        }

        target.Writer.Op(Mov, Operand(move.From, move.Bits), Operand(move.To, move.Bits));
    }

    public void VisitRegisterLoad(IrRegisterLoad load) =>
        Registers.Load(target.Writer, load.Format, Operand(load.From, Word.Bits), Registers.Quad(load.Into));

    /// <summary>`not` names its register alone; any other operation names its operand, then its register.</summary>
    public void VisitArithmetic(IrArithmetic arithmetic)
    {
        var into = Registers.Named(Registers.Quad(arithmetic.Into), arithmetic.Bits);
        if (arithmetic.Operation == IrArithmeticOperation.Not)
        {
            target.Writer.Op(Not, into);
            return;
        }

        target.Writer.Op(Arithmetic[arithmetic.Operation], Operand(arithmetic.From, arithmetic.Bits), into);
    }

    public void VisitStringMove(IrStringMove move) => String(StringMoves[move.Bits], move.Repeated);

    public void VisitStringStore(IrStringStore store) => String(StringStores[store.Bits], store.Repeated);

    public void VisitJumpWhen(IrJumpWhen jump) => target.Writer.Op(Jump + Comparisons.Condition(jump.Holds), labels.Of(jump.Target));

    public void VisitCodePoint(IrCodePoint point) => target.Writer.Label(labels.Of(point.Label));

    public void VisitWordStore(IrWordStore store) => target.Settle(Registers.Quad(store.From), store.Target);

    private void String(string mnemonic, bool repeated)
    {
        if (repeated)
        {
            target.Writer.Op(Rep, mnemonic);
            return;
        }

        target.Writer.Op(mnemonic);
    }

    /// <summary>The operand <paramref name="operand"/> names: its register at <paramref name="bits"/>, its memory from its base, or its immediate.</summary>
    private static string Operand(IrMachineOperand operand, int bits)
    {
        if (operand is IrMachineOperand.Register register)
        {
            return Registers.Named(Registers.Quad(register.Name), bits);
        }

        if (operand is IrMachineOperand.Memory memory)
        {
            return AsmWriter.Memory(memory.Offset, Registers.Quad(memory.Base));
        }

        return AsmWriter.Immediate(((IrMachineOperand.Immediate)operand).Value);
    }
}
