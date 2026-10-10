using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A function: its name, its signature, and its body, or none for a Floor leaf or a method a trait declares.</summary>
public sealed class HirFn(HirSpan span, Token name, HirSignature signature, HirBlock? body) : HirItem(span)
{
    public Token Name { get; } = name;

    public HirSignature Signature { get; } = signature;

    /// <summary>Its body; `= value` is a block of its tail alone.</summary>
    public HirBlock? Body { get; } = body;

    protected override IEnumerable<HirNode?> Parts() => [Signature, Body];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitFn(this);
}
