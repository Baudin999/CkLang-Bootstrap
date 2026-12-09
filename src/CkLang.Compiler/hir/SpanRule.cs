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
        var lines = new List<string>();
        foreach (var root in program.Roots)
        {
            Within(root, lines);
        }

        return lines;
    }

    /// <summary>Adds to <paramref name="lines"/> each node anywhere under <paramref name="parent"/> that does not lie in the node that holds it.</summary>
    private static void Within(HirNode parent, List<string> lines)
    {
        foreach (var child in parent.Children)
        {
            if (!parent.Span.Holds(child.Span))
            {
                lines.Add(Line(parent, child));
            }

            Within(child, lines);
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
