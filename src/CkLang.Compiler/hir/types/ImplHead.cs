namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// The head of an impl as the checker read it: its <see cref="TypeParameters"/>, each owned by the impl, which every
/// method of it takes first, ahead of its own, and the <see cref="Arguments"/> it gives its trait, read with them, each a
/// type or a size by its digits.
/// </summary>
public sealed record ImplHead(IReadOnlyList<TypeParameter> TypeParameters, IReadOnlyList<object> Arguments);
