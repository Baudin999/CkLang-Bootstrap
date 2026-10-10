using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`File &lt;- FileSystem`: the module that answers an effect.</summary>
public sealed class HirConfigBinding(HirSpan span, Token effect, Token provider) : HirNode(span)
{
    public Token Effect { get; } = effect;

    public Token Provider { get; } = provider;

    protected override IEnumerable<HirNode?> Parts() => [];
}
