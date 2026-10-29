using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The value at the address a word holds: a parameter or a result passed by pointer is a word that holds the address
/// of bytes another frame stores.
/// </summary>
public sealed record MirDeref(TypeId Type) : MirStep(Type)
{
    public override T Accept<T>(IMirStepVisitor<T> visitor) => visitor.VisitDeref(this);
}
