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

    protected override IEnumerable<HirNode?> Parts() => [.. Attributes, Signature, Body];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitOperator(this);
}
