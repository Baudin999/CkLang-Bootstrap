using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>The payload of a data value read as its variant <see cref="Variant"/>, the record <see cref="MirStep.Type"/>.</summary>
public sealed record MirVariant(int Variant, TypeId Type) : MirStep(Type)
{
    public override T Accept<T>(IMirStepVisitor<T> visitor) => visitor.VisitVariant(this);
}
