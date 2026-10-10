using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`operator infix + { precedence: 9, trait: Add&lt;A, B, R&gt; } (a: A, b: B) -&gt; R = trait.add(a, b)`.</summary>
public sealed class HirOperatorDecl(HirSpan span, Token fixity, IReadOnlyList<Token> glyph, IReadOnlyList<HirAttribute> attributes, HirSignature signature, HirBlock body) : HirItem(span)
{
    /// <summary>`infix` or `prefix`.</summary>
    public Token Fixity { get; } = fixity;

    /// <summary>The glyph's tokens.</summary>
    public IReadOnlyList<Token> Glyph { get; } = glyph;

    public IReadOnlyList<HirAttribute> Attributes { get; } = attributes;

    public HirSignature Signature { get; } = signature;

    public HirBlock Body { get; } = body;

    /// <summary>The operator it declares. The resolver writes it.</summary>
    public Slot<OperatorSymbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [.. Attributes, Signature, Body];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Glyph[0], Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitOperator(this);
}
