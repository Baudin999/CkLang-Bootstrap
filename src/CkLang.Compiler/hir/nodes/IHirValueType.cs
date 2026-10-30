namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A value type a source declares with fields: a <see cref="HirRecordDecl"/> or a <see cref="HirData"/>. Its head
/// names it and declares its type parameters; one that declares some is made once per instantiation.
/// </summary>
public interface IHirValueType
{
    public HirTypeHead<HirTypeParameter> Head { get; }

    /// <summary>Where it is declared.</summary>
    public HirSpan Span { get; }
}
