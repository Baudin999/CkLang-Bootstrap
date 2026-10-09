using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A place `with mut` writes: a name, a field of a place, or a slot of a place. Its root is a name.</summary>
public static class Places
{
    public static NameExpression Root(Expression place) =>
        Chain(place).Last() as NameExpression
        ?? throw new DiagnosticException(place.File, place.Span, "`with mut` writes into a place",
            "Write a name, a field or a list slot, as in `xs[i] with mut value;`.");

    /// <summary><paramref name="place"/>, then each place that holds it, out to the expression holding all of them.</summary>
    public static IEnumerable<Expression> Chain(Expression place)
    {
        for (Expression? at = place; at is not null;
             at = at is FieldExpression field ? field.Target : (at as IndexExpression)?.Target)
        {
            yield return at;
        }
    }

    /// <summary>
    /// Whether <paramref name="value"/> is a name, a field or an index read, or a call: each binds tighter than an
    /// operator, so a `::<T>` after it needs no parentheses.
    /// </summary>
    public static bool Postfix(Expression value) => value is NameExpression or FieldExpression or IndexExpression or CallExpression;

    /// <summary>
    /// The names <paramref name="place"/> reads to find its slot: its root and each index that is a name, which lowering
    /// reads in place rather than copies. Any other expression reads no name that stays bound to it.
    /// </summary>
    public static IEnumerable<NameExpression> Reads(Expression place) =>
        Chain(place).Select(at => at is IndexExpression slot ? slot.Index : at).OfType<NameExpression>();

    /// <summary>
    /// Whether two places the checker typed are one: the same declaration, and the same fields and slots of it. Two
    /// slots are one when <paramref name="slots"/> answers so; without it a slot is never the same place as another.
    /// </summary>
    public static bool Same(NodeTable<NameExpression, Node> names, Expression one, Expression other,
        Func<IndexExpression, IndexExpression, bool>? slots = null)
    {
        if (one is NameExpression name && other is NameExpression same)
        {
            return names.Of(name) == names.Of(same);
        }

        return Holders(one, other, slots) is ({ } outer, { } peer) && Same(names, outer, peer, slots);
    }

    /// <summary>The places holding two fields of one name, or two slots <paramref name="slots"/> answers are one; else null.</summary>
    private static (Expression, Expression)? Holders(Expression one, Expression other,
        Func<IndexExpression, IndexExpression, bool>? slots)
    {
        if (one is FieldExpression field && other is FieldExpression twin)
        {
            return field.Name.Text == twin.Name.Text ? (field.Target, twin.Target) : null;
        }

        return one is IndexExpression slot && other is IndexExpression peer && slots?.Invoke(slot, peer) == true
            ? (slot.Target, peer.Target)
            : null;
    }
}
