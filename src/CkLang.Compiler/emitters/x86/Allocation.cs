using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The register law: which slot lives in a register, the one answer <see cref="EmitTarget.Slot"/> reads. A slot lives
/// in a register when its function makes no call and <see cref="SlotUses"/> finds it named only as a whole word of its
/// own function. Every other slot lives at its home in the image, which stays reserved for every slot as its spill
/// home. Slots that share a home, temporaries whose lives never overlap, share its register. The homes named most
/// take the registers first, and the rest stay in memory. %rax, %rcx, %rdx, %rsi and %rdi are the emitter's scratch,
/// so the registers are the other ten. A function that calls nothing has no callee to keep a register from, and its
/// caller keeps every slot in memory, so no register is saved.
/// </summary>
public sealed class Allocation
{
    private static readonly IReadOnlyList<string> Free = [Rbx, Rbp, R8, R9, R10, R11, R12, R13, R14, R15];

    private readonly Dictionary<IrSlot, string> _registers = [];

    public static Allocation Of(IrProgram program, IReadOnlyDictionary<string, PlacedRegion> regions)
    {
        var uses = SlotUses.Of(program);
        var allocation = new Allocation();
        foreach (var function in program.Functions.Where(function => !uses.Calls(function.Symbol)))
        {
            var region = regions[function.Symbol];
            var homes = uses.Words(function.Symbol)
                .GroupBy(word => region.SlotOffset(word.Slot.Index))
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
}
