using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The proof that the resolver resolves names as the checker does today, while the checker still reads the AST. On one
/// project they agree when:
/// <list type="bullet">
/// <item>the checker accepts it only where the resolver refuses no name;</item>
/// <item>a name the checker refuses, the resolver refuses with the same code and span, or leaves open for types to settle;</item>
/// <item>every name the checker binds by its scope, the resolver binds to the same declaration, or leaves open with it among what it may be.</item>
/// </list>
/// A refusal of the checker is a name's when its message is one of the refusals of a name that names nothing or that a
/// table holds twice. Each disagreement is one line; none means they agree.
/// </summary>
public static class Agreement
{
    /// <summary>What the checker says of a name that names nothing, or of a declaration a table holds twice.</summary>
    private static readonly string[] NameRefusals =
    [
        "is not bound here", "cannot find module or effect", "declares no function", "declares no operation", "no record named",
        "no data type named", "has no variant", "names no variant", "is no trait and no type", "is no type parameter", "declares no type parameter",
        "is not known here", "which is no effect", "is not a data type, so it has no variant", "is declared twice", "declares the variant",
        "declares the field", "is already declared", "declares the type parameter", "is already a type the stdlib declares",
        "which no stdlib unit declares", "declares no method", "has no field", "is named twice", "` guards `", " binds `",
        "declares the parameter",
    ];

    /// <summary>What the checker says of an impl of a name that is no trait.</summary>
    private const string ImplOfNoTrait = "is no trait";

    public static IReadOnlyList<string> Of(Project project, Stdlib stdlib)
    {
        CheckedProgram? program = null;
        Diagnostic? refusal = null;
        try
        {
            program = TypeChecker.Check(project.Files, stdlib.Units, stdlib.TypesUnit, stdlib.OperatorTable,
                new Configuration(Project.ConfigName, project.Config));
        }
        catch (DiagnosticException refused)
        {
            refusal = refused.Diagnostic;
        }

        var named = Named(project.Hir);
        return program is not null
            ? [.. project.Refusals.Select(resolved => $"the checker accepts, and the resolver refuses: {Render(resolved)}"), .. Bindings(project, program, named)]
            : [.. Refused(refusal!, project.Refusals, named, project.Hir)];
    }

    /// <summary>The checker's refusal of a name, which the resolver refuses alike or leaves open; any other refusal is the checker's own.</summary>
    private static IEnumerable<string> Refused(Diagnostic refusal, IReadOnlyList<Diagnostic> refusals,
        IReadOnlyList<(HirNode Node, Token Name, Symbol Symbol)> named, HirProgram program)
    {
        if (!(NameRefusals.Any(refusal.Message.Contains) || refusal.Message.EndsWith(ImplOfNoTrait, StringComparison.Ordinal))
            || refusals.Any(resolved => resolved.Code == refusal.Code && resolved.Source.Path == refusal.Source.Path && resolved.Span == refusal.Span)
            || Settled(named, program).Any(span => span.File.Path == refusal.Source.Path && span.Span.Start <= refusal.Span.Start && refusal.Span.End <= span.Span.End))
        {
            return [];
        }

        return [$"the checker refuses a name the resolver does not: {Render(refusal)}"];
    }

    /// <summary>Each name the checker bound by its scope that the resolver binds otherwise.</summary>
    private static IEnumerable<string> Bindings(Project project, CheckedProgram program, IReadOnlyList<(HirNode Node, Token Name, Symbol Symbol)> named)
    {
        var resolved = new Dictionary<Token, Symbol>(ReferenceEqualityComparer.Instance);
        foreach (var name in named)
        {
            resolved.TryAdd(name.Name, name.Symbol);
        }

        foreach (var (use, declaration) in Bound(project, program))
        {
            var symbol = resolved.GetValueOrDefault(use);
            if (symbol is null || !Declares(symbol, declaration))
            {
                yield return $"{use.Text} at {Where(project, use)}: the checker binds it to the `{declaration.Text}` at {Where(project, declaration)}, "
                    + $"and the resolver to {(symbol is null ? "nothing" : SymbolPrinter.Print(symbol))}";
            }
        }
    }

    /// <summary>
    /// Whether <paramref name="symbol"/>, of the name <paramref name="use"/>, is the declaration of <paramref name="name"/>, or
    /// open with it among what it may be: a trait call's method is the trait's, and the checker binds the call to the
    /// method of the impl that answers it.
    /// </summary>
    private static bool Declares(Symbol symbol, Token name) => symbol switch
    {
        OpenVariantSymbol open => open.Candidates.Append(open.Scoped).Any(candidate => candidate is not null && SymbolNames.Of(candidate)?.Name == name),
        TraitMethodSymbol method => method.Method.Name == name || method.Method.Name.Text == name.Text,
        _ => SymbolNames.Of(symbol)?.Name == name,
    };

    /// <summary>
    /// The span of each node whose meaning types settle: a name the resolver left open, and a record literal or a
    /// pattern whose variant it left open, whose fields that variant settles too.
    /// </summary>
    private static IEnumerable<HirSpan> Settled(IReadOnlyList<(HirNode Node, Token Name, Symbol Symbol)> named, HirProgram program)
    {
        var open = new HashSet<HirNode>(named.Where(name => Open(name.Symbol)).Select(name => name.Node), ReferenceEqualityComparer.Instance);
        return open.Select(node => node.Span).Concat(program.Roots.SelectMany(Nodes)
            .Where(node => node is HirRecord or HirVariantPattern && node.Children.Any(open.Contains)).Select(node => node.Span));
    }

    private static IEnumerable<HirNode> Nodes(HirNode node) => node.Children.SelectMany(Nodes).Prepend(node);

    private static bool Open(Symbol symbol) =>
        symbol is OpenVariantSymbol or OpenCaseSymbol or OpenFieldSymbol or OpenMethodSymbol;

    /// <summary>
    /// Every name of a project file the checker bound, with the name its declaration writes: a name it read or passed,
    /// and the callee of each call it resolved by the scope or by a module's path.
    /// </summary>
    private static IEnumerable<(Token Use, Token Declaration)> Bound(Project project, CheckedProgram program)
    {
        foreach (var name in project.Files.SelectMany(Nodes).OfType<NameExpression>().Where(program.Names.Has))
        {
            yield return (name.Name, DeclaredName(program.Names.Of(name)));
        }

        foreach (var site in program.Calls.Sites.Where(site => site.Applied is null && site.Through is null))
        {
            if (site.Call.Callee is NameExpression callee)
            {
                yield return (callee.Name, site.Callee.Name);
            }
            else if (site.Call.Callee is PathExpression { Segments: [_, var member] })
            {
                yield return (member.Name, site.Callee.Name);
            }
        }
    }

    private static Token DeclaredName(Node declaration) => declaration switch
    {
        FnDecl fn => fn.Name,
        Parameter parameter => parameter.Name,
        LetStatement let => let.Name,
        LoopVariable variable => variable.Name,
        RecordDecl variant => variant.Name,
        { } other => throw new InvalidOperationException($"the checker bound a name to `{other}`, which declares no name the agreement knows"),
    };

    /// <summary>Every name of the HIR, the stdlib's and the project's, with the node that bears it and what the resolver wrote for it.</summary>
    private static IReadOnlyList<(HirNode Node, Token Name, Symbol Symbol)> Named(HirProgram program) =>
        [.. program.Roots.SelectMany(Walk)];

    private static IEnumerable<(HirNode Node, Token Name, Symbol Symbol)> Walk(HirNode node) =>
        node.Names().Select(named => (node, named.Name, named.Symbol)).Concat(node.Children.SelectMany(Walk));

    private static IEnumerable<Node> Nodes(Node node) =>
        node.Parts().OfType<Node>().SelectMany(Nodes).Prepend(node);

    private static string Where(Project project, Token name)
    {
        var file = project.Files.FirstOrDefault(file => file.Tokens().Contains(name))?.File;
        return file is null ? $"offset {name.Span.Start}" : $"{Path.GetFileName(file.Path)}:{file.Position(name.Span.Start).Line}:{file.Position(name.Span.Start).Column}";
    }

    private static string Render(Diagnostic diagnostic) => DiagnosticRenderer.Render(diagnostic, verbose: false);
}
