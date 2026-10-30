using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The name a binding gives a local, and its declaration: the place of the name itself, so two locals one statement
/// declares, or two locals of one name in nested scopes, never share a source id. <see cref="WrittenAt"/> is where the
/// binding writes the local's type, or the name's place for one that writes none, as a loop variable.
/// </summary>
public readonly record struct LocalName(string Text, SourceId Declared, SourceId WrittenAt)
{
    /// <summary>The local <paramref name="binding"/> declares, which must declare one.</summary>
    public static LocalName Of(HirNode binding) => binding.Declared is { } declared
        ? new(declared.Name, declared.Place, Written(binding)?.Id ?? declared.Place)
        : throw new InvalidOperationException("compiler bug: a local is named by a node that declares none");

    /// <summary>The type <paramref name="binding"/> writes for its local: a `let`'s, a parameter's or a typed pattern's; null when it writes none.</summary>
    private static HirType? Written(HirNode binding) => binding switch
    {
        HirBinding let => let.Type,
        HirParameter parameter => parameter.Type,
        HirBindingPattern pattern => pattern.Type,
        _ => null,
    };
}
