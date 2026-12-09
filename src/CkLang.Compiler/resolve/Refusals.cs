using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// How the resolver reports into the sink, the one owner of a fault in a name: an unknown name, or a name a table, a
/// parameter list, a literal, a pattern or a `where` holds twice. The resolver reports every one it meets and goes on;
/// a refused name holds an <see cref="UnresolvedSymbol"/> of its diagnostic, and no later layer refuses it again.
/// </summary>
public sealed class Refusals(ErrorSink sink)
{
    /// <summary>Where each refusal the resolver reported is placed.</summary>
    private readonly List<SourceId> _placed = [];

    /// <summary>Whether the resolver refused anything placed in one of <paramref name="files"/>.</summary>
    public bool AnyIn(IReadOnlyList<HirFile> files) =>
        _placed.Any(at => files.Any(file => file.Span.File == sink.Resolve(at).File));

    /// <summary>Reports a refusal at <paramref name="at"/> and answers the symbol of the name it refuses.</summary>
    public UnresolvedSymbol Refuse(SourceId at, string message, string help, string code)
    {
        var diagnostic = Diagnostic.Refusal(at, message, help, code);
        sink.Report(diagnostic);
        _placed.Add(at);
        return new UnresolvedSymbol(diagnostic);
    }

    public UnresolvedSymbol Refuse(HirSpan at, string message, string help, string code) => Refuse(at.Id, message, help, code);

    /// <summary>The refusal of <paramref name="twice"/>, the second parameter of its name that <paramref name="owner"/> declares, a function or a lambda.</summary>
    public UnresolvedSymbol Parameter(HirParameter twice, string owner) => Refuse(twice.Span, twice.Name,
        $"{owner} declares the parameter `{twice.Name.Text}` twice", "Give each parameter its own name.", ErrorCodes.DuplicateBinding);

    /// <summary>
    /// The refusal of <paramref name="name"/>, a name declared at <paramref name="at"/> that <paramref name="earlier"/>
    /// already gives a meaning: nothing in CkLang shadows. A name already refused is no meaning, so it refuses nothing.
    /// </summary>
    public void Shadows(HirSpan at, Token name, Symbol earlier)
    {
        if (SymbolNames.Of(earlier) is { } declared)
        {
            Shadows(at, name, declared);
        }
    }

    /// <summary>The refusal of <paramref name="name"/>, written at <paramref name="at"/>, that the declaration <paramref name="earlier"/> already gives a meaning.</summary>
    public void Shadows(HirSpan at, Token name, Declared earlier) =>
        Refuse(at, name, $"`{name.Text}` would shadow the name it already means, declared at {earlier.Node.Span.File.At(earlier.Name.Span.Start)}",
            "Give it a name nothing else in the program has: a name means one thing.", ErrorCodes.Shadows);

    /// <summary>
    /// The refusal of <paramref name="node"/>, a module or a namespace that the code in <paramref name="folder"/>, a
    /// full name, reaches by <paramref name="name"/>, which <paramref name="earlier"/> already gives a meaning there.
    /// </summary>
    public void Neighbour(Symbol node, string name, string folder, Symbol earlier) =>
        Reached(node, name, $"the code in `{folder}`", earlier);

    /// <summary>
    /// The refusal of <paramref name="space"/>, a namespace at the root, which the whole program reaches by its name,
    /// that <paramref name="earlier"/> already gives a meaning.
    /// </summary>
    public void Root(NamespaceSymbol space, Symbol earlier) => Reached(space, space.Name, "the whole program", earlier);

    /// <summary>
    /// The refusal of <paramref name="node"/>, a module or a namespace that <paramref name="reader"/>, the code that
    /// sees it, reaches by <paramref name="name"/>, which <paramref name="earlier"/> already gives a meaning. It is
    /// placed at the `mod` line of the module, or of the first file in the namespace. A name already refused is no
    /// meaning, so it refuses nothing.
    /// </summary>
    private void Reached(Symbol node, string name, string reader, Symbol earlier)
    {
        if (SymbolNames.Of(earlier) is not { } declared)
        {
            return;
        }

        var placed = SymbolNames.Of(node)!.Value.Node;
        var at = declared.Node.Span.File.At(declared.Name.Span.Start);
        Refuse(placed.Span, $"`{name}` names `{ModuleTable.Name(node)}` to {reader}, and it already means the name declared at {at}",
            "Give the module or the folder a name nothing it sees has: a name means one thing.", ErrorCodes.Shadows);
    }

    /// <summary>The refusal of <paramref name="name"/>, the second field of its name a literal writes or a pattern binds.</summary>
    public UnresolvedSymbol Field(HirSpan at, Token name) =>
        Refuse(at, name, $"the field `{name.Text}` is named twice", "Name each field once.", ErrorCodes.FieldTwice);

    /// <summary>The refusal of <paramref name="name"/>, written at <paramref name="at"/>, a method <paramref name="trait"/> does not declare.</summary>
    public UnresolvedSymbol Method(HirSpan at, Token name, TraitSymbol trait) =>
        Refuse(at, name, $"the trait `{trait.Trait.Head.Name.Text}` declares no method `{name.Text}`", "Call a method the trait declares.",
            ErrorCodes.NoMethod);

    /// <summary>
    /// The refusal of each bound of <paramref name="where"/>, the `where` of a trait, an impl or an arm: a bound holds
    /// the value parameters of one function's instance, so only a function's `where` writes one.
    /// </summary>
    public void NoBounds(HirWhere? where)
    {
        foreach (var bound in where?.Bounds ?? [])
        {
            Refuse(bound.Span, "only a function's `where` bounds its value parameters",
                "Write the bound on the function whose instances hold it, as `fn widen<q: Size>(…) -> … where q >= p`.", ErrorCodes.BoundForm);
        }
    }

    /// <summary>A refusal of <paramref name="name"/>, written at <paramref name="at"/>, which the scope binds nothing: <see cref="Resolve.Unbound"/>.</summary>
    public UnresolvedSymbol Unbound(HirSpan at, Token name) => Refuse(at, name, Resolve.Unbound.Message(name.Text), Resolve.Unbound.Help, Resolve.Unbound.Code);

    /// <summary>A refusal at the token <paramref name="name"/> of the node at <paramref name="at"/>.</summary>
    public UnresolvedSymbol Refuse(HirSpan at, Token name, string message, string help, string code) =>
        Refuse(at.File.Place(name.Span), message, help, code);
}
