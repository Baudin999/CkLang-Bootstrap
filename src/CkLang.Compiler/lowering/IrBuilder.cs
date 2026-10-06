using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Builds one function's blocks: hands out slots and labels, and seals each block with its terminator. It records
/// each slot's type, so layout can place the slots in the function's region.
/// </summary>
public sealed class IrBuilder
{
    private const string EntryLabel = "entry";

    private readonly List<IrBlock> _blocks = [];
    private readonly List<RegionSlot> _slots = [];
    private List<IrInstruction> _current = [];
    private IrLabel _label = new(EntryLabel);
    private int _labels;

    /// <summary>A slot for a named local, or for a temporary when <paramref name="name"/> is null.</summary>
    public IrSlot NewSlot(CkType type, string? name)
    {
        _slots.Add(new RegionSlot(name, type));
        return new IrSlot(_slots.Count - 1);
    }

    /// <summary>A word: a temporary Int that holds any scalar, extended to 64 bits.</summary>
    public IrSlot NewWord() => NewSlot(IntegerType.Int, null);

    public IrLabel NewLabel(string stem) => new($"{stem}_{_labels++}");

    public void Emit(IrInstruction instruction) => _current.Add(instruction);

    public IrSlot Constant(long value)
    {
        var slot = NewWord();
        _current.Add(new IrConst(slot, value));
        return slot;
    }

    public void Seal(IrTerminator terminator) => _blocks.Add(new IrBlock(_label, _current, terminator));

    public void Start(IrLabel label)
    {
        _label = label;
        _current = [];
    }

    public IrFunction Finish(string symbol, string function, Layouts layouts) =>
        new(symbol, layouts.Region(function, _slots), _blocks);
}
