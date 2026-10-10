using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`r: Int` of `Circle { r: Int }`: a field a record or a variant declares.</summary>
public sealed class HirFieldDecl(HirSpan span, Token name, HirType type) : HirParameter(span, name)
{
    /// <summary>Its type, which the parser requires.</summary>
    public override HirType Type { get; } = type;

    /// <summary>The field it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
