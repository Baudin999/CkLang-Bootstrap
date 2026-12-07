using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `Int` or `List&lt;Person, 12&gt;`: a type by its name, with the arguments it carries; `Todo::Task` names it through
/// the module that declares it.
/// </summary>
// navarone: 0000125
public sealed class HirNamedType(HirSpan span, Token name, IReadOnlyList<HirTypeArgument>? arguments, Token? module = null) : HirType(span)
{
    /// <summary>The module its name is written through, or null when it stands alone.</summary>
    public Token? Module { get; } = module;

    public Token Name { get; } = name;

    /// <summary>Its arguments, or null when it writes none.</summary>
    public IReadOnlyList<HirTypeArgument>? Arguments { get; } = arguments;

    /// <summary>The type, trait or type parameter its name refers to. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [.. Arguments ?? []];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];

    public override T Accept<T>(IHirTypeVisitor<T> visitor) => visitor.VisitNamed(this);
}
