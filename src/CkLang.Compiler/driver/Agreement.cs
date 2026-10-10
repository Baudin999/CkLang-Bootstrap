using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The proof that the resolver resolves names as the checker does today, while the checker still reads the AST. The
/// checker notes every name it binds as it reads, the stdlib's included, in <see cref="BoundNames"/>. On one project
/// they agree when:
/// <list type="bullet">
/// <item>every name the checker bound, before it accepted the project or refused it, the resolver binds to the same
/// declaration, or leaves open with that declaration among what it may be; a name the checker settles by the scope
/// alone, with no type read, the resolver settles, and never leaves open;</item>
/// <item>the checker accepts the project only where the resolver refuses no name;</item>
/// <item>each local and lambda of every unit, the stdlib's and the project's, the resolver owns by the declaration it is
/// written in, a function, a method, an operator, a constant or a leaf, and where the checker owns it by a function,
/// by that same function;</item>
/// <item>each lambda whose body the checker read whole captures in the resolver exactly the locals the checker saw it
/// read from outside its fence, in the order first read, and a name a `with mut` writes from inside a lambda that the
/// checker refuses as captured is among what the innermost lambda around it captures;</item>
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
        CheckedProgram? program = null;
        Diagnostic? refusal = null;
        try
        {
            program = TypeChecker.Check(project.Files, stdlib.Units, stdlib.TypesUnit, stdlib.OperatorTable,
                new Configuration(Project.ConfigName, project.Config), bound);
        }
        catch (DiagnosticException refused)
        {
            refusal = refused.Diagnostic;
        }

        var named = Names(project.Hir);
        return [
            .. Bindings(bound, named),
            .. Captures(project.Hir, bound, named),
            .. Owners(project, stdlib, program, named),
            .. program is not null
                ? project.Refusals.Select(resolved => $"the checker accepts, and the resolver refuses: {Render(resolved)}")
                : Refused(refusal!, project.Refusals, named.Values)];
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
            .Where(binding => named.GetValueOrDefault(binding.Use)?.Symbol is not { } symbol || !Declares(symbol, binding.Declaration)
                || (bound.Settled.Contains(binding.Use) && SymbolNames.Of(symbol)?.Name != binding.Declaration))
            .Select(binding => $"{Where(binding.Use, named)} {binding.Use.Text}: the checker {(bound.Settled.Contains(binding.Use) ? "settles it by the scope alone" : "binds it")} to the `{binding.Declaration.Text}` at {Where(binding.Declaration, named)}, "
                + $"and the resolver to {Resolved(binding.Use, named)}");
        var modules = bound.Modules.Distinct()
            .Where(binding => named.GetValueOrDefault(binding.Use)?.Symbol is not ModuleSymbol module || module.Name != binding.Module)
            .Select(binding => $"{Where(binding.Use, named)} {binding.Use.Text}: the checker binds it to the module `{binding.Module}`, and the resolver to {Resolved(binding.Use, named)}");
        return declarations.Concat(modules);
    }

    /// <summary>
    /// Each local and lambda of a unit, the stdlib's or the project's, that the resolver owns by other than the
    /// declaration the AST writes it in, which lowering names it by, or by none; and each the checker owns by another
    /// function than that declaration. The checker reads the bodies of the project's functions alone, so the AST is the
    /// oracle of the stdlib's functions and operators and of every constant.
    /// </summary>
    private static IEnumerable<string> Owners(Project project, Stdlib stdlib, CheckedProgram? program, IReadOnlyDictionary<Token, Named> named)
    {
        var lambdas = project.Hir.Roots.SelectMany(Nodes).OfType<HirLambda>()
            .ToDictionary(lambda => (lambda.Span.File.Path, lambda.Span.Span.Start), lambda => lambda.Owner.Value);
        var owners = new Dictionary<Token, OwnerSymbol>(ReferenceEqualityComparer.Instance);
        foreach (var (name, owner) in project.Hir.Roots.SelectMany(Nodes).SelectMany(node => node.Owned()))
        {
            owners.TryAdd(name, owner);
        }

        foreach (var (local, declaration) in stdlib.Units.Concat(project.Files).SelectMany(unit => Locals(unit, null)))
        {
            var (name, owner) = local is LambdaExpression lambda
                ? (lambda.Arrow, lambdas.GetValueOrDefault((lambda.File.Path, lambda.Span.Start)))
                : (DeclaredName(local), owners.GetValueOrDefault(DeclaredName(local)));
            if (owner is null || SymbolNames.Of(owner)?.Name != declaration)
            {
                yield return $"{Where(name, named)} {name.Text}: it is written in `{declaration.Text}` at {Where(declaration, named)}, "
                    + $"and the resolver owns it by {(owner is null ? "none" : SymbolPrinter.Print(owner))}";
            }

            if (program?.Owners.Has(local) == true && program.Owners.Of(local).Name is var function && function != declaration)
            {
                yield return $"{Where(name, named)} {name.Text}: it is written in `{declaration.Text}` at {Where(declaration, named)}, "
                    + $"and the checker owns it by the function `{function.Text}` at {Where(function, named)}";
            }
        }
    }

    /// <summary>
    /// Each local and lambda under <paramref name="node"/>, with the name of the declaration it is written in: a
    /// function's, an operation's or a method's, an operator's glyph, a constant's or a leaf's, which
    /// <paramref name="owner"/> holds once one is entered. A local is a value parameter, a lambda's parameter, a `let`,
    /// a loop variable, a value a variant pattern binds, or the binding of a pattern, `_` or `n: T`.
    /// </summary>
    private static IEnumerable<(Node Local, Token Owner)> Locals(Node node, Token? owner)
    {
        (Token? Owner, IEnumerable<Node> Locals) entered = node switch
        {
            FnDecl fn => (fn.Name, fn.Signature.Parameters.Parameters),
            OperatorDecl declaration => (declaration.GlyphTokens[0], declaration.Parameters.Parameters),
            ConstDecl constant => (constant.Name, []),
            LeafDecl leaf => (leaf.Name, []),
            LetStatement or LoopVariable => (owner, [node]),
            LambdaExpression lambda => (owner, [lambda, .. lambda.Parameters]),
            MatchPattern pattern => (owner, [.. pattern.Values?.Parameters ?? [], .. pattern.Binding is { } binding ? [binding] : Array.Empty<Node>()]),
            _ => (owner, []),
        };

        return entered.Locals.Select(local => (local, entered.Owner ?? throw new InvalidOperationException($"`{local}` declares a local outside any declaration")))
            .Concat(node.Parts().OfType<Node>().SelectMany(part => Locals(part, entered.Owner)));
    }

    /// <summary>
    /// Each lambda the checker read whole that captures in the resolver other than the locals the checker saw it read
    /// from outside its fence, and each write the checker refuses as captured that the resolver's innermost lambda
    /// around it does not capture.
    /// </summary>
    private static IEnumerable<string> Captures(HirProgram hir, BoundNames bound, IReadOnlyDictionary<Token, Named> named)
    {
        var lambdas = hir.Roots.SelectMany(Nodes).OfType<HirLambda>().ToDictionary(lambda => (lambda.Span.File.Path, lambda.Span.Span.Start));
        foreach (var lambda in bound.ReadWhole.Distinct())
        {
            var checker = bound.Captures.Where(capture => capture.Lambda == lambda).Select(capture => capture.Declaration).Distinct().ToList();
            var resolved = lambdas.GetValueOrDefault((lambda.File.Path, lambda.Span.Start));
            var resolver = resolved?.Captures.Value.Select(symbol => SymbolNames.Of(symbol)?.Name).ToList() ?? [];
            if (resolved is null || !checker.SequenceEqual(resolver))
            {
                var (line, column) = lambda.File.Position(lambda.Span.Start);
                yield return $"{Path.GetFileName(lambda.File.Path)}:{line}:{column} lambda: the checker captures {Listed(checker, named)}, and the resolver "
                    + (resolved is null ? "has no lambda here" : $"captures {Listed(resolver, named)}");
            }
        }

        foreach (var root in bound.CapturedWrites)
        {
            var around = lambdas.Values.Where(lambda => lambda.Span.File.Path == named.GetValueOrDefault(root)?.Node.Span.File.Path
                    && lambda.Span.Span.Start <= root.Span.Start && root.Span.End <= lambda.Span.Span.End)
                .MinBy(lambda => lambda.Span.Span.Length);
            if (around is null || named.GetValueOrDefault(root)?.Symbol is not { } symbol || !around.Captures.Value.Contains(symbol))
            {
                yield return $"{Where(root, named)} {root.Text}: the checker refuses its write as captured by the lambda around it, "
                    + $"and the resolver's lambda around it does not capture {Resolved(root, named)}";
            }
        }
    }

    private static string Listed(IEnumerable<Token?> declarations, IReadOnlyDictionary<Token, Named> named) =>
        declarations.Any() ? string.Join(", ", declarations.Select(declaration => declaration is null ? "a symbol of no declaration" : $"`{declaration.Text}` at {Where(declaration, named)}"))
            : "nothing";

    /// <summary>The name a local's declaration writes: a parameter's, a `let`'s or a loop variable's.</summary>
    private static Token DeclaredName(Node local) => local switch
    {
        Parameter parameter => parameter.Name,
        LetStatement let => let.Name,
        LoopVariable variable => variable.Name,
        { } other => throw new InvalidOperationException($"the checker owns `{other}` by a function, which declares no local the agreement knows"),
    };

    private static IEnumerable<HirNode> Nodes(HirNode node) => node.Children.SelectMany(Nodes).Prepend(node);

    /// <summary>
    /// Whether <paramref name="symbol"/> is the declaration that writes <paramref name="name"/>, or open with it among
    /// what it may be.
    /// </summary>
    private static bool Declares(Symbol symbol, Token name) => Referred.Of(symbol).Any(referred => SymbolNames.Of(referred)?.Name == name);

    /// <summary>Whether <paramref name="symbol"/> is open with something it may be: an open symbol of nothing is no name types settle.</summary>
    private static bool Open(Symbol symbol) =>
        symbol is OpenVariantSymbol or OpenCaseSymbol or OpenFieldSymbol or OpenMethodSymbol && Referred.Of(symbol).Any();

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
