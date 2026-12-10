using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`mod Name`, `mod Fixed provides Quad`, or `mod LinuxDisk provides File, Directory`.</summary>
public sealed class HirModule(HirSpan span, Token name, IReadOnlyList<Token> effects) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>The effects the module provides, in the order written; none when it provides none.</summary>
    public IReadOnlyList<Token> Effects { get; } = effects;

    /// <summary>Each effect it provides, or the refusal of a name that is no effect, one for each of <see cref="Effects"/>. The resolver writes them.</summary>
    public Slot<IReadOnlyList<Symbol>> Provides { get; } = new(HirPass.Resolve, empty: []);

    /// <summary>The module it declares, which every file whose `mod` line names it shares. The resolver writes it.</summary>
    public Slot<ModuleSymbol> Declares { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The mock the module holds, in any of its files, or null when it holds none. The resolver writes it on the `mod`
    /// line of every file of the module.
    /// </summary>
    public Slot<HirMock?> Mock { get; } = new(HirPass.Resolve, empty: null);

    protected override HirNode?[] Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() =>
        [(Name, Declares.Value), .. Effects.Zip(Provides.Value)];

    protected override IHirSlot[] Slots() => [Declares, Provides, Mock];
}
