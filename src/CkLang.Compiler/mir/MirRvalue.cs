namespace CkLang.Compiler.Mir;

/// <summary>What an assignment computes. The set is closed: every kind is a case of <see cref="IMirRvalueVisitor{T}"/>.</summary>
public abstract record MirRvalue
{
    private protected MirRvalue()
    {
    }

    public abstract T Accept<T>(IMirRvalueVisitor<T> visitor);
}
