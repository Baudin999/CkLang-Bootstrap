namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// The module a type is written through. It says how the source spelled a type and nothing of what the type is, so
/// every qualifier equals every other: a record that holds one compares equal whatever module each was written through.
/// </summary>
public readonly record struct Qualifier(string? Module)
{
    public bool Equals(Qualifier other) => true;

    public override int GetHashCode() => 0;
}
