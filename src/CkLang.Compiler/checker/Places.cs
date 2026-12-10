using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A place `mut … with` writes: a name, a field of a place, or a slot of a place. Its root is a name: the state of a
/// mock, as `StdioConsole::mock.lines`, is written by the mock's own functions alone, by its bare names.
/// </summary>
public static class Places
{
    public static HirName Root(HirExpression place, ErrorSink sink)
    {
        var root = Chain(place).Last();
        if (root is HirMockMember read)
        {
            throw Refuse.At(sink, read, $"`{Spans.Text(read)}` is the state of a mock, which only the mock's own functions write",
                "Call the operation the mock answers, and let its function write its state.", ErrorCodes.WriteToMock);
        }

        return root as HirName
            ?? throw Refuse.At(sink, place, "a write changes a place: a name, a field or a list slot", "Write a name, a field or a list slot, as in `mut xs[i] with value;`.", ErrorCodes.WriteNotAPlace);
    }

    /// <summary><paramref name="place"/>, then each place that holds it, out to the expression holding all of them.</summary>
    public static IEnumerable<HirExpression> Chain(HirExpression place)
    {
        for (HirExpression? at = place; at is not null; at = at is HirField field ? field.Target : (at as HirIndex)?.Target)
        {
            yield return at;
        }
    }

    /// <summary>The list <paramref name="place"/> is a slot of, or null for a name or a field.</summary>
    public static HirExpression? ListOf(HirExpression place) => (place as HirIndex)?.Target;

    /// <summary>
    /// Whether <paramref name="value"/> is a name, a field or an index read, or a call: each binds tighter than an
    /// operator, so a `::<T>` after it needs no parentheses.
    /// </summary>
    public static bool Postfix(HirExpression value) => value is HirName or HirField or HirIndex or HirCall;

    /// <summary>
    /// The name <paramref name="subject"/>, a match's subject, reads where it lies: its root when it is a name or a field
    /// of one, the place a match arm's names bind. Any other value, a read of a list slot among them, is built where the
    /// match holds it, and reads no name that stays bound to it.
    /// </summary>
    public static IEnumerable<HirName> Reads(HirExpression subject)
    {
        var at = subject;
        while (at is HirField field)
        {
            at = field.Target;
        }

        return at is HirName name ? [name] : [];
    }

    /// <summary>
    /// Whether two places the checker typed are one: the same declaration, and the same fields and slots of it. Two
    /// slots are one when <paramref name="slots"/> answers so; without it a slot is never the same place as another. A
    /// variant's name is no place, so it is never the same as another, and nothing of it is read before the checker typed it.
    /// <paramref name="phase"/> reads what each name refers to.
    /// </summary>
    public static bool Same(HirPhase phase, HirExpression one, HirExpression other, Func<HirIndex, HirIndex, bool>? slots = null)
    {
        if (one is HirName name && other is HirName same)
        {
            if (name.Symbol.Value is OpenVariantSymbol || same.Symbol.Value is OpenVariantSymbol)
            {
                return false;
            }

            return Named.Of(name, phase) == Named.Of(same, phase);
        }

        return Holders(one, other, slots) is ({ } outer, { } peer) && Same(phase, outer, peer, slots);
    }

    /// <summary>The places holding two fields of one name, or two slots <paramref name="slots"/> answers are one; else null.</summary>
    private static (HirExpression, HirExpression)? Holders(HirExpression one, HirExpression other, Func<HirIndex, HirIndex, bool>? slots)
    {
        if (one is HirField field && other is HirField twin)
        {
            return field.Name.Text == twin.Name.Text ? (field.Target, twin.Target) : null;
        }

        return one is HirIndex slot && other is HirIndex peer && slots?.Invoke(slot, peer) == true ? (slot.Target, peer.Target) : null;
    }
}
