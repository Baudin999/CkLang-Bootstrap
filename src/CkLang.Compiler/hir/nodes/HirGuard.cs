using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`T is Area and Sides`: the types or traits that guard one type parameter, each but the first after its joiner.</summary>
public sealed class HirGuard : HirNode
{
    public required Token Name { get; init; }

    public required IReadOnlyList<(Token? Joiner, HirType Type)> Types { get; init; }
}
