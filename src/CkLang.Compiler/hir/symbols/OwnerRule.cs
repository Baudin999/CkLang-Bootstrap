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
    public static IEnumerable<string> Violations(HirProgram program, ErrorSink sink) => program.Roots.SelectMany(root => Within(root, null, sink));

    private static IEnumerable<string> Within(HirNode node, OwnerSymbol? enclosing, ErrorSink sink)
    {
        var owner = node switch
        {
            HirFn fn => fn.Declares.Value,
            HirOperatorDecl declaration => declaration.Declares.Value,
            HirConst constant => constant.Declares.Value,
            _ => enclosing,
        };
        IEnumerable<(int At, string Text, OwnerSymbol Owner)> owned =
        [
            .. node is HirLambda lambda ? [(lambda.Span.Span.Start, "lambda", lambda.Owner.Value)] : Array.Empty<(int, string, OwnerSymbol)>(),
            .. node.Owned().Select(entry => (entry.Name.Span.Start, entry.Name.Text, entry.Owner)),
        ];
        return owned.Where(entry => entry.Owner != owner)
            .Select(entry => $"{Where(node, entry.At)} {entry.Text} is owned by a {SymbolPrinter.Print(entry.Owner, sink)} "
                + (owner is null ? "outside every declaration" : "other than the one its enclosing declaration holds"))
            .Concat(node.Children.SelectMany(child => Within(child, owner, sink)));
    }

    private static string Where(HirNode node, int at)
    {
        var (line, column) = node.Span.File.Position(at);
        return $"{Path.GetFileName(node.Span.File.Path)}:{line}:{column}";
    }
}
