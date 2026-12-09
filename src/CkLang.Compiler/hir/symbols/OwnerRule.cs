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
        foreach (var root in program.Roots)
        {
            foreach (var line in Within(root, sink))
            {
                yield return line;
            }
        }
    }

    /// <summary>
    /// One line per local and lambda of <paramref name="root"/> and the nodes under it owned by other than the symbol
    /// its enclosing owner declares, in source order, as the walk finds it. The walk keeps each node still to visit with
    /// the owner around it on a stack of its own, so a node costs the same at any depth.
    /// </summary>
    private static IEnumerable<string> Within(HirNode root, ErrorSink sink)
    {
        var pending = new Stack<(HirNode Node, OwnerSymbol? Enclosing)>();
        pending.Push((root, null));
        while (pending.TryPop(out var visit))
        {
            var node = visit.Node;
            var owner = Owner(node, visit.Enclosing);
            var where = owner is null ? "outside every declaration" : "other than the one its enclosing declaration holds";
            foreach (var (at, text, owned) in Owned(node))
            {
                if (owned != owner)
                {
                    yield return $"{node.Span.File.At(at)} {text} is owned by a {SymbolPrinter.Print(owned, sink)} {where}";
                }
            }

            var children = node.Children.ToList();
            for (var index = children.Count - 1; index >= 0; index--)
            {
                pending.Push((children[index], owner));
            }
        }
    }

    /// <summary>The owner <paramref name="node"/> declares, or <paramref name="enclosing"/>, the one around it, when it declares none.</summary>
    private static OwnerSymbol? Owner(HirNode node, OwnerSymbol? enclosing) => node switch
    {
        HirFn fn => fn.Declares.Value,
        HirOperatorDecl declaration => declaration.Declares.Value,
        HirConst constant => constant.Declares.Value,
        HirStateField field => field.Declares.Value,
        _ => enclosing,
    };

    /// <summary>Where each local <paramref name="node"/> declares, and the lambda it is, lies, what it is called, and what owns it.</summary>
    private static List<(int At, string Text, OwnerSymbol Owner)> Owned(HirNode node)
    {
        var owned = new List<(int At, string Text, OwnerSymbol Owner)>();
        if (node is HirLambda lambda)
        {
            owned.Add((lambda.Span.Span.Start, "lambda", lambda.Owner.Value));
        }

        foreach (var (name, owner) in node.Owned())
        {
            owned.Add((name.Span.Start, name.Text, owner));
        }

        return owned;
    }
}
