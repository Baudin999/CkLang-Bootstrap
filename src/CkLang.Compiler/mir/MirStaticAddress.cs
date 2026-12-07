namespace CkLang.Compiler.Mir;

/// <summary>The address of the static object <see cref="Static"/>, as a word: a constant's one copy, which every reader addresses.</summary>
public sealed record MirStaticAddress(MirStaticId Static) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitStaticAddress(this);
}
