using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>A place `mut … with` writes: a name, a field of a place, or a slot of a place. Its root is a name.</summary>
public static class Places
{
    public static HirName Root(HirExpression place, ErrorSink sink) =>
        Chain(place).Last() as HirName
        ?? throw Refuse.At(sink, place, "`mut … with` writes into a place", "Write a name, a field or a list slot, as in `mut xs[i] with value;`.");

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
    /// The names <paramref name="place"/> reads to find its slot: its root and each index that is a name, or a name
    /// under a `::<T>`, which lowering reads in place rather than copies. Any other expression reads no name that stays
    /// bound to it.
    /// </summary>
    public static IEnumerable<HirName> Reads(HirExpression place) =>
        Chain(place).Select(at => at is HirIndex slot ? Uncoerced(slot.Index) : at).OfType<HirName>();

    /// <summary><paramref name="value"/> under every `::<T>` around it.</summary>
    private static HirExpression Uncoerced(HirExpression value) => value is HirCoercion coercion ? Uncoerced(coercion.Value) : value;

    /// <summary>
    /// Whether two places the checker typed are one: the same declaration, and the same fields and slots of it. Two
    /// slots are one when <paramref name="slots"/> answers so; without it a slot is never the same place as another.
    /// <paramref name="phase"/> reads what each name refers to.
    /// </summary>
    public static bool Same(HirPhase phase, HirExpression one, HirExpression other, Func<HirIndex, HirIndex, bool>? slots = null)
    {
        if (one is HirName name && other is HirName same)
        {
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
