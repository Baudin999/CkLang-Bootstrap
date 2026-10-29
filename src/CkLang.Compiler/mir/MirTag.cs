using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>The tag of a data value: the number of the variant it holds, counted in source order.</summary>
public sealed record MirTag(TypeId Type) : MirStep(Type)
{
    public override T Accept<T>(IMirStepVisitor<T> visitor) => visitor.VisitTag(this);
}
