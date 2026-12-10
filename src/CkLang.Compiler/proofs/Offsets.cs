using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Which integer locals hold another local's value plus a constant at one point of a function, each its
/// <see cref="Offset"/>: a local written with a copy of another, or with a sum or a difference of another and a
/// constant, holds that local's value moved by the constant, until either is written again. A leaf's answer is exact,
/// since an answer its check refuses never runs on, so the offset is exact too; a leaf that wraps holds none, and
/// where a check answered as a value fails, the local holds no answer, so no offset either. A local holds an offset only
/// from a local written before it, and a write ends every offset that names the local it writes, so no chain of
/// offsets leads back to where it starts. The map never changes: a write replaces it, so a copy shares it.
/// </summary>
public sealed class Offsets
{
    private readonly Dictionary<MirLocal, Offset> _held;

    private Offsets(Dictionary<MirLocal, Offset> held)
    {
        _held = held;
    }

    /// <summary>No local holding another's value.</summary>
    public static Offsets None { get; } = new([]);

    /// <summary>The offset <paramref name="local"/> holds from another local, or null when it holds none.</summary>
    public Offset? Of(MirLocal local) => _held.GetValueOrDefault(local);

    /// <summary>
    /// A local other than <paramref name="local"/> that holds <paramref name="offset"/>, the same value, or null when
    /// none does.
    /// </summary>
    public MirLocal? Holding(Offset offset, MirLocal local)
    {
        foreach (var (each, held) in _held)
        {
            if (each != local && held == offset)
            {
                return each;
            }
        }

        return null;
    }

    /// <summary>
    /// These offsets once <paramref name="local"/> is written, holding <paramref name="offset"/>, or none when it is
    /// null or moves the local's own value before the write: what it held, and what any local held from it, no longer
    /// holds. A write that ends no offset and holds none leaves these offsets as they are, shared.
    /// </summary>
    public Offsets Written(MirLocal local, Offset? offset)
    {
        Offset? kept = null;
        if (offset is not null && offset.From != local)
        {
            kept = offset;
        }

        var ends = _held.Any(pair => pair.Key == local || pair.Value.From == local);
        if (kept is null && !ends)
        {
            return this;
        }

        var held = new Dictionary<MirLocal, Offset>();
        foreach (var (each, from) in _held)
        {
            if (each != local && from.From != local)
            {
                held[each] = from;
            }
        }

        if (kept is not null)
        {
            held[local] = kept;
        }

        return new(held);
    }

    /// <summary>What holds on either path, here or at <paramref name="other"/>: each offset both hold.</summary>
    public Offsets Join(Offsets other)
    {
        if (_held == other._held)
        {
            return this;
        }

        var held = new Dictionary<MirLocal, Offset>();
        foreach (var (each, offset) in _held)
        {
            if (other.Of(each) == offset)
            {
                held[each] = offset;
            }
        }

        return new(held);
    }

    /// <summary>Whether <paramref name="other"/> holds the same offsets, in whatever order.</summary>
    public bool Same(Offsets other)
    {
        if (_held.Count != other._held.Count)
        {
            return false;
        }

        foreach (var (each, offset) in _held)
        {
            if (other.Of(each) != offset)
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>Whether <paramref name="other"/> holds the same offsets in the same order: a reader of either reads the same.</summary>
    public bool Identical(Offsets other)
    {
        if (_held == other._held)
        {
            return true;
        }

        return Ordered.Same(_held, other._held, (mine, theirs) => mine == theirs);
    }
}
