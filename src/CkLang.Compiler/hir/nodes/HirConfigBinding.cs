using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`File &lt;- FileSystem`: the module that answers an effect.</summary>
public sealed class HirConfigBinding(HirSpan span, Token effect, Token provider) : HirNode(span)
{
    public Token Effect { get; } = effect;

    public Token Provider { get; } = provider;

    /// <summary>The effect it binds. The resolver writes it.</summary>
    public Slot<Symbol> EffectSymbol { get; } = new(HirPass.Resolve);

    /// <summary>The module it binds the effect to. The resolver writes it.</summary>
    public Slot<Symbol> ProviderSymbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Effect, EffectSymbol.Value), (Provider, ProviderSymbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [EffectSymbol, ProviderSymbol];
}
