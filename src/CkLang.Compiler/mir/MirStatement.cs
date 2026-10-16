namespace CkLang.Compiler.Mir;

/// <summary>A straight-line statement of a block. The set is closed: every kind is a case of <see cref="IMirStatementVisitor{T}"/>.</summary>
public abstract record MirStatement
{
    private protected MirStatement()
    {
    }

    public abstract T Accept<T>(IMirStatementVisitor<T> visitor);
}
