using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// The rule every resolved HIR keeps: each local and each lambda is owned by the very symbol its nearest enclosing
/// owner declares, one object, never an equal one: a function's, an operation's or a method's, an operator's, or a
/// constant's. Lowering names a local by its owner, so an owner minted apart from the declaration names it by a
/// declaration no item holds. The gate holds every HIR it builds to it, the stdlib's units included.
/// </summary>
public static class OwnerRule
{
    /// <summary>One line per local and lambda of <paramref name="program"/> owned by other than the symbol its enclosing owner declares.</summary>
    public static IEnumerable<string> Violations(HirProgram program, ErrorSink sink)
    {
        var lines = new List<string>();
        foreach (var root in program.Roots)
        {
            Within(root, null, sink, lines);
        }

        return lines;
    }

    /// <summary>Adds to <paramref name="lines"/> each local and lambda of <paramref name="node"/> and the nodes under it that breaks the rule.</summary>
    private static void Within(HirNode node, OwnerSymbol? enclosing, ErrorSink sink, List<string> lines)
    {
        var owner = node switch
        {
            HirFn fn => fn.Declares.Value,
            HirOperatorDecl declaration => declaration.Declares.Value,
            HirConst constant => constant.Declares.Value,
            HirStateField field => field.Declares.Value,
            _ => enclosing,
        };
        IEnumerable<(int At, string Text, OwnerSymbol Owner)> owned =
        [
            .. node is HirLambda lambda ? [(lambda.Span.Span.Start, "lambda", lambda.Owner.Value)] : Array.Empty<(int, string, OwnerSymbol)>(),
            .. node.Owned().Select(entry => (entry.Name.Span.Start, entry.Name.Text, entry.Owner)),
        ];
        foreach (var entry in owned.Where(entry => entry.Owner != owner))
        {
            var where = owner is null ? "outside every declaration" : "other than the one its enclosing declaration holds";
            lines.Add($"{node.Span.File.At(entry.At)} {entry.Text} is owned by a {SymbolPrinter.Print(entry.Owner, sink)} {where}");
        }

        foreach (var child in node.Children)
        {
            Within(child, owner, sink, lines);
        }
    }
}
