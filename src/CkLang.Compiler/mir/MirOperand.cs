namespace CkLang.Compiler.Mir;

/// <summary>A value a statement or a terminator reads. The set is closed: every kind is a case of <see cref="IMirOperandVisitor{T}"/>.</summary>
public abstract record MirOperand
{
    private protected MirOperand()
    {
    }

    public abstract T Accept<T>(IMirOperandVisitor<T> visitor);
}
