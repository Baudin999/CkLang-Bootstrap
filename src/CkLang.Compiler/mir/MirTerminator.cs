namespace CkLang.Compiler.Mir;

/// <summary>How a block ends. The set is closed: every kind is a case of <see cref="IMirTerminatorVisitor{T}"/>.</summary>
public abstract record MirTerminator
{
    private protected MirTerminator()
    {
    }

    public abstract T Accept<T>(IMirTerminatorVisitor<T> visitor);
}
