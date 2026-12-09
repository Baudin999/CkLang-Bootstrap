namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// What one pass settles for one node, written into the node itself, not kept beside it in a table. Only the pass the
/// slot names writes it, once, while its phase runs; a second write throws. It is read only once that phase is sealed:
/// an earlier read throws. A slot made with an empty value takes it when the phase seals without writing it; any
/// other slot left unwritten fails the seal, so a pass cannot skip a node. A slot made with an abandoned value takes it
/// when its pass abandons a tree it refused, or one it does not read, and only then: <see cref="HirNode.Abandon"/>.
/// </summary>
public sealed class Slot<T> : IHirSlot
{
    private readonly HirPass _pass;
    private readonly bool _optional;
    private readonly T? _empty;
    private readonly bool _abandonable;
    private readonly T? _abandoned;
    private HirPhase? _phase;
    private T? _value;

    /// <summary>A slot <paramref name="pass"/> must write.</summary>
    public Slot(HirPass pass) => _pass = pass;

    /// <summary>A slot <paramref name="pass"/> may write, which holds <paramref name="empty"/> when it does not.</summary>
    public Slot(HirPass pass, T empty)
    {
        _pass = pass;
        _optional = true;
        _empty = empty;
    }

    /// <summary>
    /// A slot <paramref name="pass"/> must write, which holds <paramref name="abandoned"/> where the pass abandons the
    /// tree that holds it.
    /// </summary>
    public static Slot<T> Abandonable(HirPass pass, T abandoned) => new(pass, abandoned, abandonable: true);

    private Slot(HirPass pass, T abandoned, bool abandonable)
    {
        _pass = pass;
        _abandonable = abandonable;
        _abandoned = abandoned;
    }

    /// <summary>What the pass wrote, once its phase is sealed.</summary>
    public T Value => _phase is { Sealed: true }
        ? _value!
        : throw new InvalidOperationException($"a slot of the {_pass.Name} pass is read before that pass sealed it");

    /// <summary>
    /// What the pass wrote once its phase is sealed, and the default before: for a node whose parts a later pass adds,
    /// which a walk of the tree reaches once that pass is sealed and not before.
    /// </summary>
    public T? Settled => _phase is { Sealed: true } ? _value : default;

    /// <summary>
    /// What <paramref name="phase"/> wrote here, read back by the pass that wrote it while its phase runs, or what the
    /// sealed base of <paramref name="phase"/> wrote, the stdlib's compile its program extends.
    /// </summary>
    public T Written(HirPhase phase)
    {
        if (phase == _phase)
        {
            if (phase.Sealed)
            {
                throw NotReadBack();
            }

            return _value!;
        }

        if (!phase.Reads(_phase))
        {
            throw NotReadBack();
        }

        return _value!;
    }

    private InvalidOperationException NotReadBack() =>
        new($"a slot of the {_pass.Name} pass is read back by a phase that did not write it");

    /// <summary>
    /// What the pass wrote, read by a reader that holds <paramref name="phase"/>, the phase of its pass: read back while
    /// the phase runs, and read once it is sealed. While the phase runs, a slot it has not written throws, even one it
    /// may leave empty: its empty value is only settled when the phase seals, so no reader sees a value a later write
    /// changes.
    /// </summary>
    public T Read(HirPhase phase) => phase.Sealed && phase == _phase ? Value : Written(phase);

    /// <summary>
    /// Whether <paramref name="phase"/>, still running, wrote it, or its sealed base did, so its pass reads back what
    /// it settled once.
    /// </summary>
    public bool Holds(HirPhase phase)
    {
        if (phase == _phase)
        {
            return !phase.Sealed;
        }

        return phase.Reads(_phase);
    }

    public void Write(HirPhase phase, T value)
    {
        if (phase.Pass != _pass || phase.Sealed || _phase is not null)
        {
            throw new InvalidOperationException(_phase is not null
                ? $"a slot of the {_pass.Name} pass is written twice"
                : $"a slot of the {_pass.Name} pass is written by the {phase.Pass.Name} pass, {(phase.Sealed ? "sealed" : "open")}");
        }

        _phase = phase;
        _value = value;
    }

    void IHirSlot.Abandon(HirPhase phase)
    {
        if (phase.Pass != _pass || phase.Sealed || _phase is not null)
        {
            return;
        }

        if (!_optional && !_abandonable)
        {
            throw new InvalidOperationException($"the {_pass.Name} pass abandons a slot it must write");
        }

        _phase = phase;
        _value = _optional ? _empty : _abandoned;
    }

    void IHirSlot.Close(HirPhase phase)
    {
        if (phase.Pass != _pass || _phase is not null)
        {
            return;
        }

        if (!_optional)
        {
            throw new InvalidOperationException($"the {_pass.Name} pass sealed a slot it never wrote");
        }

        _phase = phase;
        _value = _empty;
    }
}
