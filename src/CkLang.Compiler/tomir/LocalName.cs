using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The name a binding gives a local, and its declaration: the place of the name itself, so two locals one statement
/// declares, or two locals of one name in nested scopes, never share a source id.
/// </summary>
public readonly record struct LocalName(string Text, SourceId Declared)
{
    /// <summary>The local <paramref name="binding"/> declares, which must declare one.</summary>
    public static LocalName Of(HirNode binding) => binding.Declared is { } declared
        ? new(declared.Name, declared.Place)
        : throw new InvalidOperationException("compiler bug: a local is named by a node that declares none");
}
