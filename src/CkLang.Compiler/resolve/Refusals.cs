using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Every diagnostic the resolver reports, in the order it meets them, each with the code and the span the checker gives
/// the same refusal today: an unknown name, or a name a table, a parameter list, a literal, a pattern or a `where`
/// holds twice. The resolver reports every one it meets
/// and goes on; a refused name holds an <see cref="UnresolvedSymbol"/> of its diagnostic.
/// </summary>
public sealed class Refusals
{
    private readonly List<Diagnostic> _all = [];

    public IReadOnlyList<Diagnostic> All => _all;

    /// <summary>Reports <paramref name="diagnostic"/> and answers the symbol of the name it refuses.</summary>
    public UnresolvedSymbol Refuse(Diagnostic diagnostic)
    {
        _all.Add(diagnostic);
        return new UnresolvedSymbol(diagnostic);
    }

    public UnresolvedSymbol Refuse(HirSpan at, string message, string help, string? code = null) =>
        Refuse(new Diagnostic(at.File, at.Span, code, message, help));

    /// <summary>The refusal of <paramref name="twice"/>, the second parameter of its name that <paramref name="owner"/> declares, a function or a lambda.</summary>
    public UnresolvedSymbol Parameter(HirParameter twice, string owner) => Refuse(twice.Span, twice.Name,
        $"{owner} declares the parameter `{twice.Name.Text}` twice", "Give each parameter its own name.", ErrorCodes.DuplicateBinding);

    /// <summary>The refusal of <paramref name="name"/>, the second field of its name a literal writes or a pattern binds.</summary>
    public UnresolvedSymbol Field(HirSpan at, Token name) =>
        Refuse(at, name, $"the field `{name.Text}` is named twice", "Name each field once.");

    /// <summary>A refusal at the token <paramref name="name"/> of the node at <paramref name="at"/>.</summary>
    public UnresolvedSymbol Refuse(HirSpan at, Token name, string message, string help, string? code = null) =>
        Refuse(new Diagnostic(at.File, name.Span, code, message, help));
}
