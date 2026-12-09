using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers one MIR function to LIR and lays out its frame. Local i becomes slot i: a scalar takes a word, a float slot a
/// word whose low bytes hold its encoding, and any other value the bytes of its layout. A place becomes the address
/// mode the layout layer's offsets and strides give it, and one an x86 address cannot express in one, as a slot of a
/// list that lies at a word index, first takes the address of what it reaches so far into a word slot of its own. Those slots are
/// temporaries after the locals'. The frame holds every slot that lives in memory, after the outgoing area its calls
/// pass their values past the registers in; a slot that lives in a register takes none of it. A parameter past the
/// registers is passed: it lies in its caller's outgoing area, where <see cref="CallWords"/> puts it.
/// </summary>
public sealed class FunctionLowering : IMirOperandVisitor<IrOperand>
{
    private const string FrameHelp =
        "Every slot of a frame and the words above it are reached from the frame's base; hold fewer or smaller values in one function's locals.";

    private readonly MirFunction _function;
    private readonly TypeTable _types;
    private readonly List<TypeLayout> _slots;
    private readonly List<IrTemporary> _words = [];
    private readonly ErrorSink _sink;
    private List<IrInstruction> _emitted = [];
    private int _outgoing;

    /// <summary>The lowering of <paramref name="function"/>, each instruction it emits taking the source <paramref name="sink"/> marks as worked on.</summary>
    public FunctionLowering(MirFunction function, TypeTable types, Layouts layouts, ErrorSink sink)
    {
        _function = function;
        _types = types;
        _sink = sink;
        Layouts = layouts;
        Parameters = CallWords.Of([.. function.Parameters.Select(Slot)], slot => Float(slot) is not null);
        Passed = Parameters.OnStack.ToDictionary(passed => passed.Value, passed => passed.Offset);
        _slots = [.. function.Locals.Select(local => types[local.Type].Scalar ? Layouts.Word : layouts.Of(local.Type, local.WrittenAt))];
    }

    public Layouts Layouts { get; }

    /// <summary>Where each parameter arrives, as <see cref="CallWords"/> places the slot it arrives in.</summary>
    public CallWords.Placed<IrSlot> Parameters { get; }

    /// <summary>Each parameter its caller passes on the stack, with its offset in the incoming area.</summary>
    public IReadOnlyDictionary<IrSlot, int> Passed { get; }

    /// <summary>
    /// The format of the float <paramref name="slot"/> holds when it is a local of a float type, or null. A temporary
    /// the lowering adds holds a word.
    /// </summary>
    public FloatFormat? Float(IrSlot slot) => slot.Index < _function.Locals.Count ? Float(_function.Locals[slot.Index].Type) : null;

    /// <summary>The format of the float the value <paramref name="operand"/> reads, or null when it reads no float.</summary>
    public FloatFormat? Float(MirOperand operand) => Float(operand.Accept(new MirOperandType(_function.Locals)));

    /// <summary>The format of a value of <paramref name="type"/> when it is a float, or null.</summary>
    public FloatFormat? Float(TypeId type) => _types[type] is ConcreteFloat number ? number.Format : null;

    /// <summary>
    /// The frame of every slot the function's lowering took, once each slot of <paramref name="registers"/> lives in
    /// its register, as the layout layer lays it out: its outgoing area, as large as the most values a call of it passes
    /// on the stack, then its locals that live in memory, then the temporaries it added that do. A slot in a register
    /// and a passed slot take no byte. The function reaches from its base past the frame to the return address, the
    /// registers it saves and the words passed to it, so a frame whose bytes and those take more than
    /// <see cref="IrTarget.Reach"/> is refused.
    /// </summary>
    public IrFrame Frame(IReadOnlyDictionary<IrSlot, IrRegister> registers)
    {
        var above = IrFrame.Above(registers) + Parameters.StackBytes;
        var name = _function.Name.Label;
        var (frame, bytes) = Layouts.Frame(_slots, Locals(), Temporaries(), Passed, registers, _outgoing, IrTarget.Reach - above);
        return frame ?? throw _sink.Refuse(_function.Source, string.Create(CultureInfo.InvariantCulture,
                    $"the frame of `{name}` takes {bytes} bytes, and with the {above} above it, its return address, the registers it saves and the words passed to it, `{name}` reaches {bytes + above}, past the {IrTarget.Reach} bytes an address of the target reaches"),
                FrameHelp, ErrorCodes.PastTheReach);
    }

    /// <summary>Each local the source names, in the order of its slot, with the bytes its layout takes.</summary>
    private IReadOnlyList<IrLocal> Locals()
    {
        var locals = new List<IrLocal>();
        for (var index = 0; index < _function.Locals.Count; index++)
        {
            var local = _function.Locals[index];
            if (local.Name is not { } name)
            {
                continue;
            }

            var label = _function.Name.Slot(name);
            locals.Add(new IrLocal(new IrSlot(index), local.Source, label, local.Written, local.Type, _slots[index].Size));
        }

        return locals;
    }

    /// <summary>
    /// Every slot the source names no local for, in the order of its slot: each temporary of the MIR function, with the
    /// source it was made for, then each word the lowering added, lowered from the node worked on when it was added.
    /// </summary>
    private IReadOnlyList<IrTemporary> Temporaries()
    {
        var temporaries = new List<IrTemporary>();
        for (var index = 0; index < _function.Locals.Count; index++)
        {
            var local = _function.Locals[index];
            if (local.Name is not null)
            {
                continue;
            }

            temporaries.Add(new IrTemporary(new IrSlot(index), local.Source, local.Lowered, local.Written, local.Type, _slots[index].Size));
        }

        temporaries.AddRange(_words);
        return temporaries;
    }

    /// <summary>Where the values of a call of <paramref name="arguments"/> travel; the outgoing area holds those it passes on the stack.</summary>
    public CallWords.Placed<MirOperand> Call(IReadOnlyList<MirOperand> arguments)
    {
        var placed = CallWords.Of(arguments, argument => Float(argument) is not null);
        _outgoing = Math.Max(_outgoing, placed.StackBytes);
        return placed;
    }

    public static IrSlot Slot(MirLocal local) => new(local.Index);

    /// <summary>The capacity of the list <paramref name="list"/>.</summary>
    public int Capacity(TypeId list) => _types.List(list).Capacity;

    /// <summary>
    /// A word slot of the function's own, after every slot it holds, which holds a value of the type written
    /// <paramref name="written"/>, lowered from the MIR node worked on.
    /// </summary>
    public IrSlot Temporary(string written)
    {
        _slots.Add(Layouts.Word);
        var slot = new IrSlot(_slots.Count - 1);
        var source = _sink.Working ?? throw new InvalidOperationException("the LIR lowering adds a slot where no MIR node is worked on");
        _words.Add(new IrTemporary(slot, source, Lowered: true, written, Type: null, Layouts.Word.Size));
        return slot;
    }

    public void Emit(IrInstruction instruction) => _emitted.Add(instruction with
    {
        Source = _sink.Working ?? throw new InvalidOperationException("the LIR lowering emits an instruction where no MIR node is worked on"),
    });

    /// <summary>The instructions emitted since the last take, in order.</summary>
    public IReadOnlyList<IrInstruction> Take()
    {
        var taken = _emitted;
        _emitted = [];
        return taken;
    }

    /// <summary>Where the value at <paramref name="place"/> lies, once any address it reaches through is taken.</summary>
    public IrLocation Location(MirPlace place) => Walk(place).At;

    /// <summary>Where the occupancy bits of the list at <paramref name="list"/> lie, as the layout layer lays them out.</summary>
    public IrLocation Bits(MirPlace list)
    {
        var at = Location(list);
        return at with { Offset = at.Offset + ((BoundedLayout)Layouts.Of(list.Type)).Bits.Offset };
    }

    /// <summary>The scalar at <paramref name="place"/>, stored as the layout layer stores it.</summary>
    public IrPlace Scalar(MirPlace place)
    {
        var walk = Walk(place);
        return new(walk.At, walk.Stored ?? Layouts.Stored(place.Type));
    }

    private PlaceWalk Walk(MirPlace place)
    {
        var walk = new PlaceWalk(this, new IrLocation(Slot(place.Local), Indirect: false, 0, null, 0), _function.Locals[place.Local.Index].Type);
        foreach (var step in place.Steps)
        {
            step.Accept(walk);
        }

        return walk;
    }

    /// <summary>The word an instruction reads for <paramref name="operand"/>.</summary>
    public IrOperand Word(MirOperand operand) => operand.Accept(this);

    public IrOperand VisitRead(MirRead read) => new IrOperand.InSlot(Slot(read.Local));

    public IrOperand VisitConstant(MirConstant constant) => Constant(constant.Value);

    /// <summary>The integer format the value <paramref name="operand"/> reads is held in, as its type in the program's table says.</summary>
    public IntegerFormat Format(MirOperand operand) => _types[operand.Accept(new MirOperandType(_function.Locals))].Held;

    /// <summary>
    /// The 64 bits of the word that holds <paramref name="value"/>, a value of a type of at most the word's width: its
    /// low 64 bits in two's complement, so a u64 past 2^63 and a negative i64 both set the top bit.
    /// </summary>
    public static IrOperand.Constant Constant(Int128 value) =>
        value >= IntegerFormat.Word(signed: true).Min && value <= IntegerFormat.Word(signed: false).Max
            ? new(unchecked((long)(ulong)(value & IntegerFormat.Word(signed: false).Max)))
            : throw new InvalidOperationException($"compiler bug: the constant {value} lies past every type a word holds");

    public IrOperand VisitLoaded(MirLoaded loaded) => new IrOperand.InPlace(Scalar(loaded.Place));

    /// <summary>The lowering into LIR runs after closure conversion, which spreads every closure into the words it carries.</summary>
    public IrOperand VisitClosure(MirClosure closure) => throw ClosureConversion.Remaining();
}
