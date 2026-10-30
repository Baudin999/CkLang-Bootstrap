using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A value type a source declares with fields: a <see cref="HirRecordDecl"/> or a <see cref="HirData"/>. Its head
/// names it and declares its type parameters; one that declares some is a type once per instance.
/// </summary>
public abstract class HirValueType(HirSpan span, HirTypeHead<HirTypeParameter> head) : HirItem(span)
{
    /// <summary>Its name, and the type parameters it declares.</summary>
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    /// <summary>The type it declares at <paramref name="arguments"/>, one per type parameter, none when it declares none.</summary>
    public abstract CkType Instance(IReadOnlyList<CkType> arguments);
}
