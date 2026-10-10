using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The proof that the resolver resolves names as the checker does today, while the checker still reads the AST. The
/// checker notes every name it binds as it reads, the stdlib's included, in <see cref="BoundNames"/>. On one project
/// they agree when:
/// <list type="bullet">
/// <item>every name the checker bound, before it accepted the project or refused it, the resolver binds to the same
/// declaration, or leaves open with that declaration among what it may be;</item>
/// <item>the checker accepts the project only where the resolver refuses no name;</item>
/// <item>a name the checker refuses, the resolver refuses with the same code and span, or leaves open at that very name
/// for types to settle.</item>
/// </list>
/// A refusal of the checker is a name's when its message is one of the refusals of a name that names nothing or that a
/// table, a list or a pattern holds twice. Each disagreement is one line; none means they agree.
/// </summary>
public static class Agreement
{
    /// <summary>What the checker says of a name that names nothing, or of a name a table, a list or a pattern holds twice.</summary>
    private static readonly string[] NameRefusals =
    [
        "is not bound here", "cannot find module or effect", "declares no function", "declares no operation", "no record named",
        "no data type named", "has no variant", "names no variant", "is no trait and no type", "is no type parameter", "declares no type parameter",
        "is not known here", "which is no effect", "is not a data type, so it has no variant", "is declared twice", "declares the variant",
        "declares the field", "is already declared", "declares the type parameter", "is already a type the stdlib declares",
        "which no stdlib unit declares", "declares no method", "has no field", "is named twice", "` guards `", " binds `",
        "declares the parameter",
    ];

    /// <summary>
    /// What the checker says of a value of a type parameter that lacks a field, whose words a name's refusal shares: the
    /// value's type is refused there, not a name.
    /// </summary>
    private static readonly string[] TypeRefusals =
    [
        "an unguarded type parameter, which has", "until a `match` narrows it", "its guard gives the methods of",
        "where no arm or test proves", "the element of a bare",
    ];

    /// <summary>What the checker says of an impl of a name that is no trait.</summary>
    private const string ImplOfNoTrait = "is no trait";

    public static IReadOnlyList<string> Of(Project project, Stdlib stdlib)
    {
        var bound = new BoundNames();
        Diagnostic? refusal = null;
        try
        {
            TypeChecker.Check(project.Files, stdlib.Units, stdlib.TypesUnit, stdlib.OperatorTable,
                new Configuration(Project.ConfigName, project.Config), bound);
        }
        catch (DiagnosticException refused)
        {
            refusal = refused.Diagnostic;
        }

        var named = Names(project.Hir);
        return [
            .. Bindings(bound, named),
            .. refusal is null
                ? project.Refusals.Select(resolved => $"the checker accepts, and the resolver refuses: {Render(resolved)}")
                : Refused(refusal, project.Refusals, named.Values)];
    }

    /// <summary>
    /// The checker's refusal of a name, which the resolver refuses alike, or leaves open at that very name; any other
    /// refusal is the checker's own.
    /// </summary>
    private static IEnumerable<string> Refused(Diagnostic refusal, IReadOnlyList<Diagnostic> refusals, IEnumerable<Named> named)
    {
        if (!(NameRefusals.Any(refusal.Message.Contains) || refusal.Message.EndsWith(ImplOfNoTrait, StringComparison.Ordinal))
            || TypeRefusals.Any(refusal.Message.Contains)
            || refusals.Any(resolved => resolved.Code == refusal.Code && resolved.Source.Path == refusal.Source.Path && resolved.Span == refusal.Span)
            || named.Any(name => Open(name.Symbol) && name.Node.Span.File.Path == refusal.Source.Path && name.Name.Span == refusal.Span))
        {
            return [];
        }

        return [$"the checker refuses a name the resolver does not: {Render(refusal)}"];
    }

    /// <summary>Each name the checker bound that the resolver binds otherwise, or not at all.</summary>
    private static IEnumerable<string> Bindings(BoundNames bound, IReadOnlyDictionary<Token, Named> named)
    {
        var declarations = bound.Declarations.Distinct()
            .Where(binding => named.GetValueOrDefault(binding.Use)?.Symbol is not { } symbol || !Declares(symbol, binding.Declaration))
            .Select(binding => $"{Where(binding.Use, named)} {binding.Use.Text}: the checker binds it to the `{binding.Declaration.Text}` at {Where(binding.Declaration, named)}, "
                + $"and the resolver to {Resolved(binding.Use, named)}");
        var modules = bound.Modules.Distinct()
            .Where(binding => named.GetValueOrDefault(binding.Use)?.Symbol is not ModuleSymbol module || module.Name != binding.Module)
            .Select(binding => $"{Where(binding.Use, named)} {binding.Use.Text}: the checker binds it to the module `{binding.Module}`, and the resolver to {Resolved(binding.Use, named)}");
        return declarations.Concat(modules);
    }

    /// <summary>
    /// Whether <paramref name="symbol"/> is the declaration that writes <paramref name="name"/>, or open with it among
    /// what it may be.
    /// </summary>
    private static bool Declares(Symbol symbol, Token name) => Referred.Of(symbol).Any(referred => SymbolNames.Of(referred)?.Name == name);

    private static bool Open(Symbol symbol) =>
        symbol is OpenVariantSymbol or OpenCaseSymbol or OpenFieldSymbol or OpenMethodSymbol;

    /// <summary>Every name of the HIR, the stdlib's and the project's, by its token, with the node that bears it and what the resolver wrote for it.</summary>
    private static Dictionary<Token, Named> Names(HirProgram program)
    {
        var named = new Dictionary<Token, Named>(ReferenceEqualityComparer.Instance);
        foreach (var name in program.Roots.SelectMany(Walk))
        {
            named.TryAdd(name.Name, name);
        }

        return named;
    }

    private static IEnumerable<Named> Walk(HirNode node) =>
        node.Names().Select(named => new Named(node, named.Name, named.Symbol)).Concat(node.Children.SelectMany(Walk));

    private static string Resolved(Token use, IReadOnlyDictionary<Token, Named> named) =>
        named.GetValueOrDefault(use)?.Symbol is { } symbol ? SymbolPrinter.Print(symbol) : "nothing";

    /// <summary>`Main.ck:4:9`, where the HIR bears <paramref name="name"/>, or its offset when no node of it does.</summary>
    private static string Where(Token name, IReadOnlyDictionary<Token, Named> named)
    {
        if (named.GetValueOrDefault(name)?.Node.Span.File is not { } file)
        {
            return $"offset {name.Span.Start}";
        }

        var (line, column) = file.Position(name.Span.Start);
        return $"{Path.GetFileName(file.Path)}:{line}:{column}";
    }

    private static string Render(Diagnostic diagnostic) => DiagnosticRenderer.Render(diagnostic, verbose: false);

    /// <summary>A name of the HIR, the node that bears it, and what the resolver wrote for it.</summary>
    private sealed record Named(HirNode Node, Token Name, Symbol Symbol);
}
