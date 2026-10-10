using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`mod Name`, or `mod Fixed provides Quad`.</summary>
public sealed class HirModule(HirSpan span, Token name, Token? effect) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>The effect the module provides, or null.</summary>
    public Token? Effect { get; } = effect;

    /// <summary>The effect it provides, or null when it provides none. The resolver writes it.</summary>
    public Slot<Symbol?> Provides { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => Effect is { } effect && Provides.Value is { } provided ? [(effect, provided)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Provides];
}
