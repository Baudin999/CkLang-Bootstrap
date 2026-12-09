namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A type a declaration makes, known by the name of its declaration and its type arguments: a <see cref="RecordType"/>
/// or a <see cref="DataType"/>. One of a declaration that declares no type parameters has none, and so has a variant,
/// whose data type carries them.
/// </summary>
public interface IDeclaredType
{
    /// <summary>The name of its declaration, `Pair` of `Pair&lt;Int, Bool&gt;`; a variant's own, `Some`.</summary>
    public string Declared { get; }

    /// <summary>One type per type parameter of its declaration, as written.</summary>
    public IReadOnlyList<CkType> Arguments { get; }

    /// <summary>The part each argument gives, as <see cref="DataType.Parts"/> says.</summary>
    public IReadOnlyList<string?> Parts { get; }
}
