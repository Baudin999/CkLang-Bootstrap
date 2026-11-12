using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`n` of `n =&gt; n &gt; 2`, or `acc: Int`: a parameter of a lambda, which may leave out its type.</summary>
public sealed class HirLambdaParameter(HirSpan span, Token name, HirType? type) : HirLocalParameter(span, name)
{
    /// <summary>Its type, or null when none is written.</summary>
    public override HirType? Type { get; } = type;
}
