using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The one rule of what a tail position is: where an expression answers its function's answer and nothing waits on it.
/// The checker marks the self-calls there in place, and the translation asks the same rule where a mark lies.
/// </summary>
public static class TailPositions
{
    /// <summary>
    /// The expressions at which a body ending in <paramref name="tail"/> answers: the tail itself, or, where it is an
    /// `if` or a `match`, the tails of each branch and of each arm, and so on inward. None for a body with no tail.
    /// </summary>
    public static IEnumerable<HirExpression> Of(HirExpression? tail)
    {
        if (tail is HirIf choice)
        {
            return Of(choice.Then.Tail).Concat(Of(choice.Otherwise?.Tail));
        }

        if (tail is HirMatch match)
        {
            return match.Arms.SelectMany(arm => Of(arm.Body.Tail));
        }

        if (tail is null)
        {
            return [];
        }

        return [tail];
    }
}
