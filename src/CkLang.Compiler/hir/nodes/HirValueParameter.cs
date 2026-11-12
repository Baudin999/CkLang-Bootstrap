using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`a: A`: a value parameter of a function, an operation, a trait's or an impl's method, or an operator.</summary>
public sealed class HirValueParameter(HirSpan span, Token name, HirType type) : HirLocalParameter(span, name)
{
    /// <summary>Its type, which the parser requires.</summary>
    public override HirType Type { get; } = type;
}
