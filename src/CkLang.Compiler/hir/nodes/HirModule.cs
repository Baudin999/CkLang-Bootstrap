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

    /// <summary>The module it declares, which every file whose `mod` line names it shares. The resolver writes it.</summary>
    public Slot<ModuleSymbol> Declares { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The mock the module holds, in any of its files, or null when it holds none. The resolver writes it on the `mod`
    /// line of every file of the module.
    /// </summary>
    public Slot<HirMock?> Mock { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() =>
        [(Name, Declares.Value), .. Effect is { } effect && Provides.Value is { } provided ? [(effect, provided)] : Array.Empty<(Token, Symbol)>()];

    protected override IEnumerable<IHirSlot> Slots() => [Declares, Provides, Mock];
}
