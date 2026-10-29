using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>Field <see cref="Field"/> of a record, counted in source order: `p.y` is field 1 of `p` for `{ x, y }`.</summary>
public sealed record MirField(int Field, TypeId Type) : MirStep(Type)
{
    public override T Accept<T>(IMirStepVisitor<T> visitor) => visitor.VisitField(this);
}
