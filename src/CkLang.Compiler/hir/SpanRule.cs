using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The rule every node of a HIR keeps: it lies in its parent's file, inside its parent's span. A synthetic node keeps it
/// too, since it is made inside the source it stands for, so no node is excepted. The gate holds every HIR it builds to
/// it, the stdlib's units included.
/// </summary>
public static class SpanRule
{
    /// <summary>One line per node of <paramref name="program"/> that breaks the rule, naming it and its parent.</summary>
    public static IEnumerable<string> Violations(HirProgram program)
    {
        foreach (var root in program.Roots)
        {
            foreach (var line in Within(root))
            {
                yield return line;
            }
        }
    }

    /// <summary>Each node anywhere under <paramref name="root"/> that does not lie in the node that holds it, in source order, as the walk finds it.</summary>
    private static IEnumerable<string> Within(HirNode root)
    {
        foreach (var (node, parent) in root.Walk<HirNode?>(null, (node, _) => node))
        {
            if (parent is null)
            {
                continue;
            }

            if (!parent.Span.Holds(node.Span))
            {
                yield return Line(parent, node);
            }
        }
    }

    private static string Line(HirNode parent, HirNode child) =>
        $"{Where(child.Span)}: the {child.GetType().Name} lies outside the {parent.GetType().Name} at {Where(parent.Span)} that holds it";

    private static string Where(HirSpan span)
    {
        var (line, column) = span.File.Position(span.Span.Start);
        var (endLine, endColumn) = span.File.Position(span.Span.End);
        return $"{span.File.Shown}:{line}:{column}-{endLine}:{endColumn}";
    }
}
