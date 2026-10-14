using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Builds the blocks of the function whose symbol is <paramref name="symbol"/>: hands out slots and labels, and seals each block with its terminator. It records
/// each slot's type and each temporary's life, so layout can place the slots in the function's region. A tick passes
/// at each slot made and each <see cref="Release"/>; a temporary is born at its tick and dies at the release of the
/// statement it was made in, or at the end of the function.
/// </summary>
public sealed class IrBuilder(IntegerType word, string symbol)
{
    private const string EntryLabel = "entry";
    private const int Alive = int.MaxValue;

    private readonly List<IrBlock> _blocks = [];
    private readonly List<RegionSlot> _slots = [];

    /// <summary>The block being built: its label, and the instructions emitted into it since.</summary>
    private (IrLabel Label, List<IrInstruction> Instructions) _open = (new(EntryLabel), []);
    private int _labels;
    private int _tick;

    /// <summary>A slot for a named local, or for a temporary when <paramref name="name"/> is null.</summary>
    public IrSlot NewSlot(CkType type, string? name)
    {
        _slots.Add(new RegionSlot(name, type, _tick++, Alive));
        return new IrSlot(_slots.Count - 1, symbol);
    }

    /// <summary>
    /// The stdlib's `Int`, the type a word slot stores, and so the values a word holds: those of
    /// <see cref="IntegerType.LoweringWord"/>, the word the checker fits every lowered value to.
    /// </summary>
    public IntegerType WordType { get; } = word.HoldsAll(IntegerType.LoweringWord) && IntegerType.LoweringWord.HoldsAll(word)
        ? word
        : throw new InvalidOperationException($"compiler bug: lowering's word `{word}` is not the signed 64-bit word the checker fits values to");

    /// <summary>A word: a temporary Int that holds any scalar, extended to 64 bits.</summary>
    public IrSlot NewWord() => NewSlot(WordType, null);

    /// <summary>A computed scalar, which lies in a word whatever the expression's own type, or a constant word.</summary>
    public LoweredValue Word(IrOperand word) =>
        word.Match(Word, value => new LoweredValue.Constant(value, WordType));

    /// <summary>A computed scalar, which lies in the word <paramref name="slot"/> whatever the expression's own type.</summary>
    public LoweredValue Word(IrSlot slot) => new LoweredValue.Placed(IrPlace.Of(slot), WordType);

    public int Mark => _slots.Count;

    /// <summary>Every temporary made since <paramref name="mark"/> that still lives dies now.</summary>
    public void Release(int mark)
    {
        for (var index = mark; index < _slots.Count; index++)
        {
            if (_slots[index] is { Name: null, Dies: Alive } temporary)
            {
                _slots[index] = temporary with { Dies = _tick };
            }
        }

        _tick++;
    }

    public IrLabel NewLabel(string stem) => new($"{stem}_{_labels++}");

    public void Emit(IrInstruction instruction) => _open.Instructions.Add(instruction);

    /// <summary>A word loaded with the scalar of <paramref name="kind"/> that lies at <paramref name="place"/>.</summary>
    public IrOperand.InSlot Load(IrPlace place, IrScalar kind)
    {
        var word = NewWord();
        _open.Instructions.Add(new IrLoad(word, place, kind));
        return new(word);
    }

    /// <summary>The run-time check that a word holds a value of an integer type, bounded by what a word holds.</summary>
    public void Narrow(IrOperand word, IntegerType type) =>
        Emit(new IrNarrow(word, IrOperand.Constant.Of(Int128.Max(type.Min, WordType.Min)), IrOperand.Constant.Of(Int128.Min(type.Max, WordType.Max))));

    public void Seal(IrTerminator terminator) => _blocks.Add(new IrBlock(_open.Label, _open.Instructions, terminator));

    public void Start(IrLabel label) => _open = (label, []);

    public IrFunction Finish(string function, Layouts layouts, IReadOnlyList<IrPlace> parameters)
    {
        Release(0);
        return new(symbol, layouts.Region(function, _slots), _blocks, parameters);
    }
}
