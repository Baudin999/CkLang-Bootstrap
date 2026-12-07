using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The x86 instructions LIR selects for a copy of bytes, a zeroing of bytes and a scan of a bit string for its first
/// clear bit, emitted into <paramref name="lowering"/> over the <see cref="IrWordRegister"/>s, which no slot lives in.
/// Each takes the address of every location it reads first, and a location's address may go through
/// <see cref="IrRegisters.AddressBase"/> and <see cref="IrRegisters.AddressIndex"/>, so no register they write holds a
/// value of its own across it. A run of bytes goes widest first: a word at a time, then a tail of 4, 2 and 1 bytes as its
/// size needs. The string instructions fix their registers: `movs` copies from %rsi to %rdi, `stos` stores %rax to
/// %rdi, and `rep` counts in %rcx.
/// </summary>
public sealed class MoveSelection(FunctionLowering lowering)
{
    /// <summary>
    /// The largest run moved through a register. Up to 64 bytes the moves are at most 16 instructions and a tail of 6,
    /// which run faster than a string move starts; past it they grow by 2 instructions for each 8 bytes, while a string
    /// move stays 5 and runs as fast as the moves.
    /// </summary>
    private const int UnrolledBytes = 64;

    private const string ScanStem = "scan";
    private const string FoundStem = "found";

    /// <summary>The register a word moves, is stored from or is scanned in.</summary>
    private const IrWordRegister Value = IrWordRegister.Rax;

    /// <summary>The register an unrolled copy reads from the address of, and a scan counts the bits it passed in.</summary>
    private const IrWordRegister Source = IrWordRegister.Rcx;

    /// <summary>The register an unrolled copy or zeroing writes to the address of, and a scan reads from the address of.</summary>
    private const IrWordRegister Target = IrWordRegister.Rdx;

    /// <summary>The register a `rep` counts down in.</summary>
    private const IrWordRegister Count = IrWordRegister.Rcx;

    /// <summary>The register `movs` reads from the address of.</summary>
    private const IrWordRegister StringSource = IrWordRegister.Rsi;

    /// <summary>The register `movs` and `stos` write to the address of.</summary>
    private const IrWordRegister StringTarget = IrWordRegister.Rdi;

    /// <summary>
    /// The <paramref name="size"/> bytes at <paramref name="to"/> made equal to those at <paramref name="from"/>. Up to
    /// <see cref="UnrolledBytes"/> they move through %rax, from the address in %rcx to the address in %rdx. A larger copy
    /// is `rep movsq` and the tail: the source's address goes into %rax first, and into %rsi only once the target's
    /// address, which may go through %rsi, is in %rdi.
    /// </summary>
    public void Copy(IrLocation from, IrLocation to, int size)
    {
        if (size <= UnrolledBytes)
        {
            Emit(new IrRegisterAddress(Source, from));
            Emit(new IrRegisterAddress(Target, to));
            foreach (var (offset, bits) in Runs(size))
            {
                Emit(new IrMove(bits, new IrMachineOperand.Memory(Source, offset), Register(Value)));
                Emit(new IrMove(bits, Register(Value), new IrMachineOperand.Memory(Target, offset)));
            }

            return;
        }

        Emit(new IrRegisterAddress(Value, from));
        Emit(new IrRegisterAddress(StringTarget, to));
        Emit(new IrMove(Word.Bits, Register(Value), Register(StringSource)));
        Emit(new IrMove(Word.Bits, new IrMachineOperand.Immediate(size / Word.Bytes), Register(Count)));
        Emit(new IrStringMove(Word.Bits, Repeated: true));
        foreach (var (_, bits) in Runs(size % Word.Bytes))
        {
            Emit(new IrStringMove(bits, Repeated: false));
        }
    }

    /// <summary>
    /// The <paramref name="size"/> bytes at <paramref name="to"/> set to zero. Up to <see cref="UnrolledBytes"/> each
    /// run stores an immediate 0 through the address in %rdx. A larger zeroing is `rep stosq` of %rax, zeroed once the
    /// count is in %rcx, and the tail.
    /// </summary>
    public void Zero(IrLocation to, int size)
    {
        if (size <= UnrolledBytes)
        {
            Emit(new IrRegisterAddress(Target, to));
            foreach (var (offset, bits) in Runs(size))
            {
                Emit(new IrMove(bits, new IrMachineOperand.Immediate(0), new IrMachineOperand.Memory(Target, offset)));
            }

            return;
        }

        Emit(new IrRegisterAddress(StringTarget, to));
        Emit(new IrMove(Word.Bits, new IrMachineOperand.Immediate(size / Word.Bytes), Register(Count)));
        Cleared(Value);
        Emit(new IrStringStore(Word.Bits, Repeated: true));
        foreach (var (_, bits) in Runs(size % Word.Bytes))
        {
            Emit(new IrStringStore(bits, Repeated: false));
        }
    }

    /// <summary>
    /// The slot <paramref name="target"/> takes the index of the first clear bit of the <paramref name="bytes"/> bytes at
    /// <paramref name="bits"/>, or 8 times their count when every one is set. The bits are scanned from their address in
    /// %rdx, the bits passed counted in %rcx: a word at a time, inverted, so `tzcnt` counts the set bits below the first
    /// clear one, and the scan stops at the first word that has one. The tail goes 4, 2 and 1 bytes at a time, each
    /// loaded zero-extended, so a run whose bits are all set counts its width. The last run needs no test: its count is
    /// the answer. The answer is the count plus the bits passed, in %rax.
    /// </summary>
    public void FirstClear(IrSlot target, IrLocation bits, int bytes)
    {
        var found = lowering.CodePoint(FoundStem);
        Emit(new IrRegisterAddress(Target, bits));
        Cleared(Source);
        Cleared(Value);
        var words = bytes / Word.Bytes;
        if (words > 0)
        {
            var scan = lowering.CodePoint(ScanStem);
            Emit(new IrCodePoint(scan));
            Inverted(Word.Bits, 0);
            Emit(new IrArithmetic(IrArithmeticOperation.Compare, Word.Bits, new IrMachineOperand.Immediate(Word.Bits), Value));
            Emit(new IrJumpWhen(FloorOperation.UnsignedLess, found));
            Emit(new IrArithmetic(IrArithmeticOperation.Add, Word.Bits, new IrMachineOperand.Immediate(Word.Bytes), Target));
            Emit(new IrArithmetic(IrArithmeticOperation.Add, Word.Bits, new IrMachineOperand.Immediate(Word.Bits), Source));
            Emit(new IrArithmetic(IrArithmeticOperation.Compare, Word.Bits, new IrMachineOperand.Immediate(words * Word.Bits), Source));
            Emit(new IrJumpWhen(FloorOperation.UnsignedLess, scan));
            Cleared(Value);
        }

        var tail = Runs(bytes % Word.Bytes);
        for (var index = 0; index < tail.Count; index++)
        {
            var (offset, width) = tail[index];
            Inverted(width, offset);
            if (index == tail.Count - 1)
            {
                continue;
            }

            Emit(new IrArithmetic(IrArithmeticOperation.Compare, Word.Bits, new IrMachineOperand.Immediate(width), Value));
            Emit(new IrJumpWhen(FloorOperation.UnsignedLess, found));
            Emit(new IrArithmetic(IrArithmeticOperation.Add, Word.Bits, new IrMachineOperand.Immediate(width), Source));
        }

        Emit(new IrCodePoint(found));
        Emit(new IrArithmetic(IrArithmeticOperation.Add, Word.Bits, Register(Source), Value));
        Emit(new IrWordStore(target, Value));
    }

    /// <summary>
    /// The <paramref name="bits"/> at <paramref name="offset"/> past the address in %rdx loaded zero-extended into %rax and
    /// inverted, then the count of their trailing zeroes, the set bits below the first clear one, in %rax: a word's
    /// bits when every bit of the word is set.
    /// </summary>
    private void Inverted(int bits, int offset)
    {
        Emit(new IrRegisterLoad(new IntegerFormat(bits, Signed: false), new IrMachineOperand.Memory(Target, offset), Value));
        Emit(new IrArithmetic(IrArithmeticOperation.Not, Word.Bits, Register(Value), Value));
        Emit(new IrArithmetic(IrArithmeticOperation.TrailingZeros, Word.Bits, Register(Value), Value));
    }

    /// <summary>The whole of <paramref name="register"/> zeroed, by the `xor` of its low half with itself, which clears the half above.</summary>
    private void Cleared(IrWordRegister register) =>
        Emit(new IrArithmetic(IrArithmeticOperation.Xor, IrTarget.LongBits, Register(register), register));

    /// <summary>The runs of <paramref name="size"/> bytes, widest first, each by its offset and its width in bits.</summary>
    private static IReadOnlyList<(int Offset, int Bits)> Runs(int size)
    {
        var runs = new List<(int Offset, int Bits)>();
        var offset = 0;
        foreach (var bits in IrTarget.Widths)
        {
            var bytes = bits / Word.ByteBits;
            while (size - offset >= bytes)
            {
                runs.Add((offset, bits));
                offset += bytes;
            }
        }

        return runs;
    }

    private static IrMachineOperand.Register Register(IrWordRegister name) => new(name);

    private void Emit(IrInstruction instruction) => lowering.Emit(instruction);
}
