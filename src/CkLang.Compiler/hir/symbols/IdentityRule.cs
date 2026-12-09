using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// The rule every resolved HIR keeps: a declaration's symbol is one object, which the node that declares it holds and
/// every name that refers to it points at, settled or among an open symbol's candidates. A symbol no node holds at the
/// name it declares, as an implicit field would be without one, breaks it too. The gate holds every HIR it builds to
/// it, the stdlib's units included.
/// </summary>
public static class IdentityRule
{
    /// <summary>
    /// One line per name of the trees <paramref name="program"/> holds itself whose symbol is not the one its
    /// declaration holds, or that no declaration holds: one of those trees, or one of <paramref name="under"/>, the
    /// declarations of the stdlib a project's program extends, as <see cref="Declared"/> found them.
    /// </summary>
    public static IEnumerable<string> Violations(HirProgram program, IReadOnlyDictionary<Token, Symbol> under, ErrorSink sink)
    {
        var named = program.Roots.SelectMany(Walk).ToList();
        var declared = Declared(named);
        return named.SelectMany(entry => Referred.Of(entry.Symbol)
            .Select(referred => (Referred: referred, Held: Held(SymbolNames.Of(referred)!.Value.Name, declared, under)))
            .Where(pair => pair.Held != pair.Referred)
            .Select(pair => $"{entry.Node.Span.File.At(entry.Name.Span.Start)} {entry.Name.Text} refers to a {SymbolPrinter.Print(pair.Referred, sink)} "
                + (pair.Held is null ? "that no node holds at the name it declares" : "other than the one its declaration holds")));
    }

    /// <summary>The symbol each declaring name of the trees <paramref name="program"/> holds itself holds, by that name.</summary>
    public static IReadOnlyDictionary<Token, Symbol> Declared(HirProgram program) => Declared([.. program.Roots.SelectMany(Walk)]);

    private static Dictionary<Token, Symbol> Declared(IReadOnlyList<(HirNode Node, Token Name, Symbol Symbol)> named)
    {
        var declared = new Dictionary<Token, Symbol>(ReferenceEqualityComparer.Instance);
        foreach (var (_, name, symbol) in named.Where(entry => SymbolNames.Of(entry.Symbol)?.Name == entry.Name))
        {
            declared.TryAdd(name, symbol);
        }

        return declared;
    }

    /// <summary>The symbol the declaration at <paramref name="name"/> holds, among <paramref name="declared"/> or <paramref name="under"/>.</summary>
    private static Symbol? Held(Token name, Dictionary<Token, Symbol> declared, IReadOnlyDictionary<Token, Symbol> under) =>
        declared.GetValueOrDefault(name) ?? under.GetValueOrDefault(name);

    /// <summary>
    /// Each name <paramref name="root"/> and every node under it bear, in source order, gathered into one list: an
    /// iterator nested per node would pay the depth of the tree for every name.
    /// </summary>
    private static List<(HirNode Node, Token Name, Symbol Symbol)> Walk(HirNode root)
    {
        var named = new List<(HirNode Node, Token Name, Symbol Symbol)>();
        Walk(root, named);
        return named;
    }

    /// <summary>Adds to <paramref name="named"/> each name <paramref name="node"/> and every node under it bear, in source order.</summary>
    private static void Walk(HirNode node, List<(HirNode Node, Token Name, Symbol Symbol)> named)
    {
        foreach (var (name, symbol) in node.Names())
        {
            named.Add((node, name, symbol));
        }

        foreach (var child in node.Children)
        {
            Walk(child, named);
        }
    }
}
