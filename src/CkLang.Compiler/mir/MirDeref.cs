using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The value at the address a local of the address type holds: a parameter or a result passed by place arrives as
/// the address of bytes another frame stores.
/// </summary>
public sealed record MirDeref(TypeId Type) : MirStep(Type)
{
    public override T Accept<T>(IMirStepVisitor<T> visitor) => visitor.VisitDeref(this);
}
