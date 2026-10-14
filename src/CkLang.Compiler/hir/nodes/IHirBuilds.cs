using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An expression that may build a variant: a bare name, a path, a record literal or a call.</summary>
public interface IHirBuilds
{
    /// <summary>The variant it builds, or null. The checker writes it.</summary>
    Slot<CheckedRecord?> Builds { get; }
}
