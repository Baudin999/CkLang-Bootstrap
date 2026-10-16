using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The register law of one function: which slot lives in a register, the one answer <see cref="EmitTarget.Slot"/>
/// reads. A slot lives in a register when <see cref="SlotUses"/> finds it named only as a whole scalar of one width: a
/// word, a Bool or a narrow integer. Every other slot lives at its home in the frame, which stays reserved for every
/// slot as its spill home. The slots named most take the registers first, and the rest stay in memory. %rax, %rcx,
/// %rdx, %rsi and %rdi are the emitter's scratch, so the registers are the other ten. No function calls another yet,
/// so no register is kept for a callee and none is saved for a caller.
/// </summary>
public sealed class Allocation
{
    private static readonly IReadOnlyList<string> Free = [Rbx, Rbp, R8, R9, R10, R11, R12, R13, R14, R15];

    private readonly IrFunction _function;
    private readonly Dictionary<IrSlot, string> _registers = [];

    private Allocation(IrFunction function) => _function = function;

    public static Allocation Of(IrFunction function)
    {
        var allocation = new Allocation(function);
        var words = SlotUses.Of(function).Words
            .OrderByDescending(word => word.Count)
            .ThenBy(word => word.Slot.Index);
        foreach (var (word, register) in words.Zip(Free))
        {
            allocation._registers[word.Slot] = register;
        }

        return allocation;
    }

    /// <summary>The register <paramref name="slot"/> lives in, or null when it lives at its home in the frame.</summary>
    public string? Register(IrSlot slot) => _registers.GetValueOrDefault(slot);

    /// <summary>
    /// The offset of <paramref name="slot"/>'s home from the frame's base, for an operand that addresses it. A slot that
    /// lives in a register is never read at its home, so asking for its address is a miscompile and throws.
    /// </summary>
    public int Home(IrSlot slot) => Register(slot) is { } register
        ? throw new InvalidOperationException($"{_function.Symbol}#{slot.Index} lives in {register}, so it has no address")
        : _function.Frame.Slots[slot.Index].Offset;
}
