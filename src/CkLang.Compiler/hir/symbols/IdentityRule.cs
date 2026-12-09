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
    /// The names the trees a program holds itself bear, walked once: each with the node that bears it and its symbol,
    /// and the symbol each declaring name holds, by that name.
    /// </summary>
    public sealed class Names
    {
        internal Names(IReadOnlyList<(HirNode Node, Token Name, Symbol Symbol)> borne, IReadOnlyDictionary<Token, Symbol> declared)
        {
            Borne = borne;
            Declared = declared;
        }

        /// <summary>The symbol each declaring name holds, by that name, which the names of a program over this one may point at.</summary>
        public IReadOnlyDictionary<Token, Symbol> Declared { get; }

        internal IReadOnlyList<(HirNode Node, Token Name, Symbol Symbol)> Borne { get; }
    }

    /// <summary>The names the trees <paramref name="program"/> holds itself bear, as <see cref="Names"/> says.</summary>
    public static Names Of(HirProgram program)
    {
        var borne = new List<(HirNode Node, Token Name, Symbol Symbol)>();
        foreach (var root in program.Roots)
        {
            borne.AddRange(Walk(root));
        }

        var declared = new Dictionary<Token, Symbol>(ReferenceEqualityComparer.Instance);
        foreach (var (_, name, symbol) in borne)
        {
            if (SymbolNames.Of(symbol)?.Name == name)
            {
                declared.TryAdd(name, symbol);
            }
        }

        return new Names(borne, declared);
    }

    /// <summary>
    /// One line per name of <paramref name="names"/> whose symbol is not the one its declaration holds, or that no
    /// declaration holds: one of those names, or one of <paramref name="under"/>, the declarations of the stdlib a
    /// project's program extends, as <see cref="Names.Declared"/> found them.
    /// </summary>
    public static IEnumerable<string> Violations(Names names, IReadOnlyDictionary<Token, Symbol> under, ErrorSink sink)
    {
        foreach (var (node, name, symbol) in names.Borne)
        {
            foreach (var referred in Referred.Of(symbol))
            {
                var held = Held(SymbolNames.Of(referred)!.Value.Name, names.Declared, under);
                if (held == referred)
                {
                    continue;
                }

                var wrong = held is null ? "that no node holds at the name it declares" : "other than the one its declaration holds";
                yield return $"{node.Span.File.At(name.Span.Start)} {name.Text} refers to a {SymbolPrinter.Print(referred, sink)} {wrong}";
            }
        }
    }

    /// <summary>The symbol the declaration at <paramref name="name"/> holds, among <paramref name="declared"/> or <paramref name="under"/>.</summary>
    private static Symbol? Held(Token name, IReadOnlyDictionary<Token, Symbol> declared, IReadOnlyDictionary<Token, Symbol> under) =>
        declared.GetValueOrDefault(name) ?? under.GetValueOrDefault(name);

    /// <summary>Each name <paramref name="root"/> and every node under it bear, in source order.</summary>
    private static IEnumerable<(HirNode Node, Token Name, Symbol Symbol)> Walk(HirNode root)
    {
        foreach (var node in root.Nodes)
        {
            foreach (var (name, symbol) in node.Names())
            {
                yield return (node, name, symbol);
            }
        }
    }
}
