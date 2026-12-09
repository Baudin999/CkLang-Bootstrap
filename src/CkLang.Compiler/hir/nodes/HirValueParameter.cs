using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `a: A`: a value parameter of a function, an operation, a trait's or an impl's method, or an operator. A function's
/// may be `mut a: A`, which writes the place its call passes where it lies.
/// </summary>
public sealed class HirValueParameter(HirSpan span, Token? mut, Token name, HirType type) : HirLocalParameter(span, name)
{
    /// <summary>The `mut` of a parameter that writes the place its call passes, or null for one that is read only.</summary>
    public Token? Mut { get; } = mut;

    public override bool IsMut => Mut is not null;

    /// <summary>Its type, which the parser requires.</summary>
    public override HirType Type { get; } = type;
}
