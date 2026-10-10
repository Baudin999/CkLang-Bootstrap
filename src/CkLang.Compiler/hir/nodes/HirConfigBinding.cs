using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`File &lt;- FileSystem`: the module that answers an effect.</summary>
public sealed class HirConfigBinding : HirNode
{
    public required Token Effect { get; init; }

    public required Token Provider { get; init; }
}
