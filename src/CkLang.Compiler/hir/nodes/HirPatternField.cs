using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One entry of a <see cref="HirPatternList"/>: the pattern of a variant's one value, as `Circle { r }` in
/// `Some(Circle { r })`, or a field and the pattern it matches, `a: p`, or `a` alone, whose pattern binds it by its name.
/// </summary>
public sealed class HirPatternField(HirSpan span, Token? name, HirPattern pattern) : HirNode(span)
{
    /// <summary>The field it matches, written or, for `a` alone, its binding's name; null for a variant's one value.</summary>
    public Token? Name { get; } = name;

    public HirPattern Pattern { get; } = pattern;

    /// <summary>Whether it is `a` alone, which binds the field by its name.</summary>
    public bool Alone => Name is { } name && Pattern is HirBindingPattern { Type: null } binding && binding.Name == name;

    /// <summary>
    /// The refusal of the field it names, which its variant or record does not declare or which the pattern names twice,
    /// or null. The resolver writes it.
    /// </summary>
    public Slot<UnresolvedSymbol?> Refusal { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Pattern];

    protected override IEnumerable<IHirSlot> Slots() => [Refusal];
}
