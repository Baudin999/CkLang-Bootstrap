namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// What one pass settles for one node, written into the node itself, not kept beside it in a table. Only the pass the
/// slot names writes it, once, while its phase runs; a second write throws. It is read only once that phase is sealed:
/// an earlier read throws. A slot made with an empty value takes it when the phase seals without writing it; any
/// other slot left unwritten fails the seal, so a pass cannot skip a node.
/// </summary>
public sealed class Slot<T> : IHirSlot
{
    private readonly HirPass _pass;
    private readonly bool _optional;
    private readonly T? _empty;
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

    /// <summary>What the pass wrote, once its phase is sealed.</summary>
    public T Value => _phase is { Sealed: true }
        ? _value!
        : throw new InvalidOperationException($"a slot of the {_pass.Name} pass is read before that pass sealed it");

    /// <summary>What <paramref name="phase"/> wrote here, read back by the pass that wrote it while its phase runs.</summary>
    public T Written(HirPhase phase) => phase == _phase && !phase.Sealed
        ? _value!
        : throw new InvalidOperationException($"a slot of the {_pass.Name} pass is read back by a phase that did not write it");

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
