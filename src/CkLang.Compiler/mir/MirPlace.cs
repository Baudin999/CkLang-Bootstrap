using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Where a value lies: the local <see cref="Local"/>, then the <see cref="Steps"/> that reach into it, each a part of
/// the value the steps before it reach. <see cref="Type"/> is the type of the value it names: the last step's, or the
/// local's when it takes none. A place holds no byte offset, stride or address mode: the lowering into LIR asks the
/// layout layer for each step's.
/// </summary>
public sealed record MirPlace(MirLocal Local, TypeId Type, IReadOnlyList<MirStep> Steps)
{
    /// <summary>The whole of the local <paramref name="local"/>, a value of <paramref name="type"/>.</summary>
    public static MirPlace Of(MirLocal local, TypeId type) => new(local, type, []);

    /// <summary>
    /// The value at the address the local <paramref name="pointer"/>, of the address type <paramref name="address"/>,
    /// holds, a value of <paramref name="type"/>.
    /// </summary>
    public static MirPlace Pointed(MirLocal pointer, TypeId address, TypeId type) => Of(pointer, address).Then(new MirDeref(type));

    /// <summary>Field <paramref name="field"/> of the record here, a value of <paramref name="type"/>.</summary>
    public MirPlace Field(int field, TypeId type) => Then(new MirField(field, type));

    /// <summary>The payload of the data value here, read as its variant <paramref name="variant"/>, the record <paramref name="type"/>.</summary>
    public MirPlace Variant(int variant, TypeId type) => Then(new MirVariant(variant, type));

    /// <summary>The tag of the data value here, which counts its variants, read as <paramref name="type"/>.</summary>
    public MirPlace Tag(TypeId type) => Then(new MirTag(type));

    /// <summary>The live length of the list here, of the list type <see cref="Type"/>, read as <paramref name="type"/>.</summary>
    public MirPlace Length(TypeId type) => Then(new MirLength(Type, type));

    /// <summary>The slot of the list here that <paramref name="slot"/> names.</summary>
    public MirPlace Index(MirIndex slot) => Then(slot);

    private MirPlace Then(MirStep step) => new(Local, step.Type, [.. Steps, step]);
}
