namespace CkLang.Compiler.Foundation;

/// <summary>
/// The one table of the concrete types of a program, each described once, type i being <c>this[new TypeId(i)]</c>. The
/// lowering of the HIR to MIR builds it, the MIR program owns it, and the lowering into LIR reads it. After
/// monomorphisation every type is concrete, so it holds no type parameter.
/// </summary>
public sealed class TypeTable(IReadOnlyList<ConcreteType> types)
{
    public ConcreteType this[TypeId id] => types[id.Index];

    public int Count => types.Count;

    /// <summary>The list <paramref name="id"/> names, which a reader of an index or a length step knows it is.</summary>
    public ConcreteList List(TypeId id) =>
        this[id] as ConcreteList ?? throw new InvalidOperationException($"compiler bug: `{this[id].Name}` is no list");
}
