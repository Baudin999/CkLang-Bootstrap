using System.Numerics;
using Row = CkLang.Compiler.ToLir.LinearProgram.Row;
using Relation = CkLang.Compiler.ToLir.LinearProgram.Relation;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The heaviest walk through a graph from its first node, where some nodes share a bound on how often a walk visits them
/// together: the chain of calls one run of a recursion takes, each node a function that holds its counts, each bound the
/// N of a function's `rec&lt;N&gt;` over its instances. Each visit of a node takes its bytes, each step along an arc the
/// arc's bytes, and the walk ends at a node that may end it, taking that node's end. Visits may repeat, so finding it is
/// an integer program: how often the walk takes each arc, and where it ends. Each node is left as often as it is entered,
/// the first once less and the last once more, each bound holds, and the arcs taken form one walk, joined to the first
/// node. Its linear program, <see cref="LinearProgram"/>, drops the last two demands; branch and bound puts them back. A
/// vertex where an arc is taken a fraction of a time branches on that count, at most its floor or at least its ceiling,
/// and a vertex whose arcs form a loop apart from the first node branches on that loop: no arc inside it, or one arc into
/// it at least. Each branch keeps every walk of its parent but one side, so the best vertex that is a walk is the best walk.
/// </summary>
public static class HeaviestWalk
{
    /// <summary>
    /// The heaviest walk through <paramref name="nodes"/> along <paramref name="arcs"/> from node 0, each node of a bound
    /// visited together no more than <paramref name="bounds"/> holds for it; none when no node it reaches may end it.
    /// </summary>
    public static Walk? Of(IReadOnlyList<Node> nodes, IReadOnlyList<BigInteger> bounds, IReadOnlyList<Arc> arcs)
    {
        var ends = Enumerable.Range(0, nodes.Count).Where(node => nodes[node].End is not null).ToList();
        var variables = arcs.Count + ends.Count;
        var rows = Rows(nodes, bounds, arcs, ends);
        var weights = new List<BigInteger>();
        foreach (var arc in arcs)
        {
            weights.Add(arc.Bytes + nodes[arc.To].Bytes);
        }

        foreach (var end in ends)
        {
            weights.Add(nodes[end].End!.Value);
        }

        LinearProgram.Solution? best = null;
        var pending = new Stack<List<Row>>();
        pending.Push([]);
        while (pending.TryPop(out var branch))
        {
            var solution = LinearProgram.Maximise(variables, [.. rows, .. branch], weights);
            if (solution is null)
            {
                continue;
            }

            if (best is not null && solution.Value <= best.Value)
            {
                continue;
            }

            if (Fraction(solution) is { } fraction)
            {
                var value = solution.Values[fraction];
                var above = Row.Of(fraction, Relation.AtLeast, value.Ceiling);
                var below = Row.Of(fraction, Relation.AtMost, value.Floor);
                pending.Push([.. branch, above]);
                pending.Push([.. branch, below]);
                continue;
            }

            if (Apart(nodes.Count, arcs, solution.Values) is { } loop)
            {
                var into = Into(arcs, loop);
                var inside = Inside(arcs, loop);
                pending.Push([.. branch, into]);
                pending.Push([.. branch, inside]);
                continue;
            }

            best = solution;
        }

        if (best is null)
        {
            return null;
        }

        return Walked(nodes, arcs, ends, best);
    }

    /// <summary>
    /// The rows every walk holds: each node left as often as it is entered, the first node once less and the node it ends
    /// at once more, and each bound's nodes entered together no more than its N, less the first node's visit.
    /// </summary>
    private static List<Row> Rows(IReadOnlyList<Node> nodes, IReadOnlyList<BigInteger> bounds, IReadOnlyList<Arc> arcs, List<int> ends)
    {
        var rows = new List<Row>();
        for (var node = 0; node < nodes.Count; node++)
        {
            var terms = new Dictionary<int, BigInteger>();
            for (var index = 0; index < arcs.Count; index++)
            {
                if (arcs[index].From == node)
                {
                    Add(terms, index, 1);
                }

                if (arcs[index].To == node)
                {
                    Add(terms, index, -1);
                }
            }

            var end = ends.IndexOf(node);
            if (end >= 0)
            {
                terms[arcs.Count + end] = 1;
            }

            rows.Add(new Row(terms, Relation.Exactly, node == 0 ? 1 : 0));
        }

        for (var bound = 0; bound < bounds.Count; bound++)
        {
            var terms = new Dictionary<int, BigInteger>();
            for (var index = 0; index < arcs.Count; index++)
            {
                if (nodes[arcs[index].To].Bound == bound)
                {
                    terms[index] = 1;
                }
            }

            var most = bounds[bound];
            if (nodes[0].Bound == bound)
            {
                most -= 1;
            }

            rows.Add(new Row(terms, Relation.AtMost, most));
        }

        return rows;
    }

    /// <summary>Adds <paramref name="coefficient"/> to the term of <paramref name="variable"/>.</summary>
    private static void Add(Dictionary<int, BigInteger> terms, int variable, BigInteger coefficient)
    {
        terms[variable] = terms.GetValueOrDefault(variable) + coefficient;
    }

    /// <summary>
    /// The nodes of a loop the arcs taken, as <paramref name="values"/> holds them, form apart from node 0, or none
    /// when every arc taken is joined to it.
    /// </summary>
    private static HashSet<int>? Apart(int count, IReadOnlyList<Arc> arcs, IReadOnlyList<Rational> values)
    {
        var joined = new int[count];
        for (var node = 0; node < count; node++)
        {
            joined[node] = node;
        }

        int Root(int node)
        {
            while (joined[node] != node)
            {
                node = joined[node];
            }

            return node;
        }

        var taken = Enumerable.Range(0, arcs.Count).Where(index => values[index].Sign > 0).ToList();
        foreach (var index in taken)
        {
            joined[Root(arcs[index].From)] = Root(arcs[index].To);
        }

        var first = Root(0);
        foreach (var index in taken)
        {
            var root = Root(arcs[index].From);
            if (root != first)
            {
                return [.. Enumerable.Range(0, count).Where(node => Root(node) == root)];
            }
        }

        return null;
    }

    /// <summary>The row that takes one arc into <paramref name="loop"/> at least.</summary>
    private static Row Into(IReadOnlyList<Arc> arcs, HashSet<int> loop)
    {
        var terms = new Dictionary<int, BigInteger>();
        for (var index = 0; index < arcs.Count; index++)
        {
            if (!loop.Contains(arcs[index].From) && loop.Contains(arcs[index].To))
            {
                terms[index] = 1;
            }
        }

        return new Row(terms, Relation.AtLeast, 1);
    }

    /// <summary>The row that takes no arc inside <paramref name="loop"/>.</summary>
    private static Row Inside(IReadOnlyList<Arc> arcs, HashSet<int> loop)
    {
        var terms = new Dictionary<int, BigInteger>();
        for (var index = 0; index < arcs.Count; index++)
        {
            if (loop.Contains(arcs[index].From) && loop.Contains(arcs[index].To))
            {
                terms[index] = 1;
            }
        }

        return new Row(terms, Relation.AtMost, 0);
    }

    /// <summary>The walk <paramref name="solution"/> takes, whole numbers each.</summary>
    private static Walk Walked(IReadOnlyList<Node> nodes, IReadOnlyList<Arc> arcs, List<int> ends, LinearProgram.Solution solution)
    {
        var uses = new List<BigInteger>();
        var visits = new BigInteger[nodes.Count];
        visits[0] = 1;
        for (var index = 0; index < arcs.Count; index++)
        {
            var use = solution.Values[index].Numerator;
            uses.Add(use);
            visits[arcs[index].To] += use;
        }

        var bytes = solution.Value.Numerator + nodes[0].Bytes;
        return new Walk(bytes, visits, uses, End(arcs, ends, solution));
    }

    /// <summary>The node of <paramref name="ends"/> the walk of <paramref name="solution"/> ends at.</summary>
    private static int End(IReadOnlyList<Arc> arcs, List<int> ends, LinearProgram.Solution solution)
    {
        for (var end = 0; end < ends.Count; end++)
        {
            if (solution.Values[arcs.Count + end].Sign > 0)
            {
                return ends[end];
            }
        }

        throw new InvalidOperationException("compiler bug: a walk that holds every row ends nowhere");
    }

    /// <summary>The first variable <paramref name="solution"/> gives a value that is not a whole number, or none.</summary>
    private static int? Fraction(LinearProgram.Solution solution)
    {
        for (var variable = 0; variable < solution.Values.Count; variable++)
        {
            if (!solution.Values[variable].IsInteger)
            {
                return variable;
            }
        }

        return null;
    }

    /// <summary>
    /// A node: the bytes each visit takes, the bound it shares with other nodes, if any, and what a walk that ends at it
    /// takes past it, or none when no walk ends there.
    /// </summary>
    public sealed record Node(BigInteger Bytes, int? Bound, BigInteger? End);

    /// <summary>An arc from one node to another, and the bytes each step along it takes between their visits.</summary>
    public sealed record Arc(int From, int To, BigInteger Bytes);

    /// <summary>
    /// A walk: the bytes it takes, each node's visits, the first node's included, how often it takes each arc, and the
    /// node it ends at.
    /// </summary>
    public sealed record Walk(BigInteger Bytes, IReadOnlyList<BigInteger> Visits, IReadOnlyList<BigInteger> Uses, int End);
}
