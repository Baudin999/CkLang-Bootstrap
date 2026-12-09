using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `C&lt;size: n&gt;` of a result or a `let`: <see cref="Base"/>, a type parameter a trait guards, with the field
/// <see cref="Field"/> of <see cref="Trait"/> set to <see cref="Value"/>. A field a trait declares is a value parameter
/// of every type that implements it, so the type is the one the impl at the type the base stands for names with its
/// field at the value: once a substitution makes the base that type, <see cref="Impls"/> answers it, as `List&lt;Int,
/// size: 8&gt;` with `size` set to 2 is `List&lt;Int, size: 2&gt;`. Until then it stays itself, and spells its part as
/// <see cref="Written"/>, as `Foo::x` where two traits declare an `x`. The impls are where it asks and the spelling is
/// how it was written, no part of what it is: two are one type when their base, their field and their value are.
/// </summary>
public sealed record FieldSetType(CkType Base, HirTrait Trait, HirTypeParameter Field, string Written, CkType Value, ITraitImpls Impls) : CkType
{
    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitSet(this);

    public bool Equals(FieldSetType? other) =>
        other is not null && other.Base == Base && other.Trait == Trait && other.Field == Field && other.Value == Value;

    public override int GetHashCode() => HashCode.Combine(Base, Field, Value);

    protected override string Spelled(Func<CkType, string> part) => $"{part(Base)}<{Written}: {part(Value)}>";

    /// <summary>
    /// The type it is once <paramref name="replaced"/> stands for its base and <paramref name="value"/> for its value: the
    /// type the impl at the base names with the field set, once the base is no type parameter, else itself with them. A
    /// refused base stays refused.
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

        return Impls.Set(Trait, replaced, Field, value) ?? throw new InvalidOperationException(
            $"compiler bug: `{replaced}` has no impl of `{Trait.Head.Name.Text}` that sets `{Field.Name.Text}` to {value}, which the instance that makes it refuses first");
    }
}
