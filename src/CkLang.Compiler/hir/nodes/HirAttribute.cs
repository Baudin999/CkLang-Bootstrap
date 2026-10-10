using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: value` of a machine leaf or an operator; after `trait` the value is a type.</summary>
public sealed class HirAttribute : HirNode
{
    public required Token Name { get; init; }

    public HirExpression? Value { get; init; }

    public HirType? Type { get; init; }
}
