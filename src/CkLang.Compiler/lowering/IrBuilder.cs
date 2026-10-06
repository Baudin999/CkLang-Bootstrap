using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Lowering;

/// <summary>Builds one function's blocks: hands out slots and labels, and seals each block with its terminator.</summary>
public sealed class IrBuilder
{
    private const string EntryLabel = "entry";

    private readonly List<IrBlock> _blocks = [];
    private List<IrInstruction> _current = [];
    private IrLabel _label = new(EntryLabel);
    private int _slots;
    private int _labels;

    public IrSlot NewSlot() => new(_slots++);

    public IrLabel NewLabel(string stem) => new($"{stem}_{_labels++}");

    public void Emit(IrInstruction instruction) => _current.Add(instruction);

    public IrSlot Constant(long value)
    {
        var slot = new IrSlot(_slots++);
        _current.Add(new IrConst(slot, value));
        return slot;
    }

    public void Seal(IrTerminator terminator) => _blocks.Add(new IrBlock(_label, _current, terminator));

    public void Start(IrLabel label)
    {
        _label = label;
        _current = [];
    }

    public IrFunction Finish(string symbol) => new(symbol, _slots, _blocks);
}
