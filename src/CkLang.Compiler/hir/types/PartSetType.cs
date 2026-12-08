using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `C&lt;size: n&gt;` or `T&lt;places: q&gt;` of a type that sets: <see cref="Base"/>, a type parameter, with
/// <see cref="Part"/> set to <see cref="Value"/>. Once a substitution makes the base a type, the part answers it, as
/// `List&lt;Int, 8&gt;` with `size` set to 2 is `List&lt;Int, 2&gt;`. Until then it stays itself, and spells its part as
/// <see cref="Written"/>, as `Foo::x` where two traits declare an `x`. The spelling is how it was written, no part of
/// what it is: two are one type when their base, their part and their value are.
/// </summary>
public sealed record PartSetType(CkType Base, SetPart Part, string Written, CkType Value) : CkType
{
    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitSet(this);

    public bool Equals(PartSetType? other) =>
        other is not null && other.Base == Base && other.Part == Part && other.Value == Value;

    public override int GetHashCode() => HashCode.Combine(Base, Part, Value);

    protected override string Spelled(Func<CkType, string> part) => $"{part(Base)}<{Written}: {part(Value)}>";

    /// <summary>
    /// The type it is once <paramref name="replaced"/> stands for its base and <paramref name="value"/> for its value: the
    /// base with its part set, once the base is no type parameter, else itself with them. A refused base stays refused.
    /// </summary>
    public CkType At(CkType replaced, CkType value)
    {
        if (replaced is ErrorType)
        {
            return replaced;
        }

        if (replaced is TypeParameter)
        {
            return this with { Base = replaced, Value = value };
        }

        return Part.On(replaced, value) ?? throw new InvalidOperationException(
            $"compiler bug: `{replaced}` has no part `{Written}` that takes {value}, which the instance that makes it refuses first");
    }
}

/// <summary>What a <see cref="PartSetType"/> sets on the type its base stands for.</summary>
public abstract record SetPart
{
    /// <summary><paramref name="at"/> with this part set to <paramref name="value"/>, or null when it has no such part.</summary>
    public abstract CkType? On(CkType at, CkType value);
}

/// <summary>
/// The field <see cref="Field"/> of <see cref="Trait"/>, a value parameter of every type that implements it, set through
/// the impl at the type, which <see cref="Impls"/> answers. The impls are where it asks, no part of what it is.
/// </summary>
public sealed record TraitFieldPart(HirTrait Trait, HirTypeParameter Field, ITraitImpls Impls) : SetPart
{
    public override CkType? On(CkType at, CkType value) => Impls.Set(Trait, at, Field, value);

    public bool Equals(TraitFieldPart? other) => other is not null && other.Trait == Trait && other.Field == Field;

    public override int GetHashCode() => HashCode.Combine(Trait, Field);
}

/// <summary>
/// The value parameter named <see cref="Name"/> that the type declares, as `places` of
/// `newtype Decimal&lt;places: Size&gt;`, set by <see cref="Types"/>. The types are where it asks, no part of what it is.
/// </summary>
public sealed record OwnPart(string Name, ITypeParts Types) : SetPart
{
    public override CkType? On(CkType at, CkType value) => Types.Own(at, Name, value);

    public bool Equals(OwnPart? other) => other is not null && other.Name == Name;

    public override int GetHashCode() => StringComparer.Ordinal.GetHashCode(Name);
}
