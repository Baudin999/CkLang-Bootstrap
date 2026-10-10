namespace CkLang.Compiler.Hir.Nodes;

/// <summary>What an arm or a type test matches: an integer, a variant, a binding with its type, or a bare name.</summary>
public abstract class HirPattern(HirSpan span) : HirNode(span)
{
    public abstract T Accept<T>(IHirPatternVisitor<T> visitor);
}
