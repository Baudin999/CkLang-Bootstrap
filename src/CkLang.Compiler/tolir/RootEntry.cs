using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The function the crt's `_start` calls for a root, <see cref="IrTarget.EntrySymbol"/>: it calls the root and answers
/// the run's exit status, which `_start` hands to exit_group. `main` answers it as the Int it returns, which the entry
/// takes into a slot of its own, a temporary lowered from the root, and returns; a test returns no word, and its run exits 0 once it returns. The entry
/// is a function like any other, so it takes on the stack what its frame takes: the return address `_start`'s call
/// pushes, and for `main` the register its slot lives in.
/// </summary>
public static class RootEntry
{
    private const int Passed = 0;

    /// <summary>The entry passes nothing to its root, so its frame holds no outgoing area.</summary>
    private const int Outgoing = 0;

    private static readonly IrLabel Calls = new("calls");
    private static readonly IrLabel Returns = new("returns");
    private static readonly IrLabel Return = new("return");

    /// <summary>
    /// The entry of <paramref name="root"/>, the function of symbol <paramref name="symbol"/>, whose types lie in
    /// <paramref name="types"/>, and the read-only data its code reads.
    /// </summary>
    public static (IrFunction Function, IReadOnlyList<IrStatic> Data) Of(MirFunction root, string symbol, TypeTable types)
    {
        IrSlot? word = null;
        IrOperand status = FunctionLowering.Constant(Passed);
        IReadOnlyList<IrTemporary> temporaries = [];
        if (root.Returns is { } returns)
        {
            var slot = new IrSlot(0);
            word = slot;
            status = new IrOperand.InSlot(slot);
            temporaries = [new IrTemporary(slot, root.Source, Lowered: true, types[returns].Name, returns, Layouts.Word.Size)];
        }

        IReadOnlyList<IrBlock> blocks =
        [
            new IrBlock(Calls, [], new IrCall(symbol, [], [], word, null, new IrDestination.Point(Returns)) { Source = root.Source }, root.Source),
            new IrBlock(Returns, [], new IrReturn(status, Return) { Source = root.Source }, root.Source),
        ];
        var registers = RegisterAllocation.Of([], blocks, _ => false);
        IReadOnlyList<TypeLayout> slots = word is null ? [] : [Layouts.Word];
        var (frame, _) = Layouts.Frame(slots, [], temporaries, new Dictionary<IrSlot, int>(), registers, Outgoing, IrTarget.Reach - IrFrame.Above(registers));
        if (frame is null)
        {
            throw new InvalidOperationException("compiler bug: the frame of an entry, at most one word, lies past the reach of the target");
        }

        return LirBuilder.Function(IrTarget.EntrySymbol, IrTarget.EntrySymbol, IrTarget.EntrySymbol, frame, [], [], blocks, root.Source);
    }
}
