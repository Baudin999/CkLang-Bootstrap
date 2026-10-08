using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The register law: which slot lives in a register, the one answer <see cref="EmitTarget.Slot"/> reads. A slot lives
/// in a register when its function makes no call and <see cref="SlotUses"/> finds it named only as a whole scalar of one
/// width in its own function: a word, a Bool or a narrow integer. Every other slot lives at its home in the image,
/// which stays reserved for every slot as its spill home. Slots that share a home, temporaries whose lives never
/// overlap, share its register. The homes named most take the registers first, and the rest stay in memory. %rax,
/// %rcx, %rdx, %rsi and %rdi are the emitter's scratch, so the registers are the other ten. A function that calls
/// nothing has no callee to keep a register from, and its caller keeps every slot in memory, so no register is saved.
/// </summary>
public sealed class Allocation
{
    private static readonly IReadOnlyList<string> Free = [Rbx, Rbp, R8, R9, R10, R11, R12, R13, R14, R15];

    private readonly IReadOnlyDictionary<string, PlacedRegion> _regions;
    private readonly Dictionary<IrSlot, string> _registers = [];

    private Allocation(IReadOnlyDictionary<string, PlacedRegion> regions) => _regions = regions;

    public static Allocation Of(IrProgram program, IReadOnlyDictionary<string, PlacedRegion> regions)
    {
        var uses = SlotUses.Of(program);
        var allocation = new Allocation(regions);
        foreach (var function in program.Functions.Where(function => !uses.Calls(function.Symbol)))
        {
            var homes = uses.Words(function.Symbol)
                .GroupBy(word => allocation.Offset(word.Slot))
                .OrderByDescending(home => home.Sum(word => word.Count))
                .ThenBy(home => home.Key);
            foreach (var (home, register) in homes.Zip(Free))
            {
                foreach (var word in home)
                {
                    allocation._registers[word.Slot] = register;
                }
            }
        }

        return allocation;
    }

    /// <summary>The register <paramref name="slot"/> lives in, or null when it lives at its home in the image.</summary>
    public string? Register(IrSlot slot) => _registers.GetValueOrDefault(slot);

    /// <summary>
    /// The offset of <paramref name="slot"/>'s home in the image, for an operand that addresses it. A slot that lives
    /// in a register is never read at its home, so asking for its address is a miscompile and throws.
    /// </summary>
    public int Home(IrSlot slot) => Register(slot) is { } register
        ? throw new InvalidOperationException($"{slot.Function}#{slot.Index} lives in {register}, so it has no address")
        : Offset(slot);

    private int Offset(IrSlot slot) => _regions[slot.Function].SlotOffset(slot.Index);
}
