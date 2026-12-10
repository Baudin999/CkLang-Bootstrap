using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A call of a Floor leaf of the kernel, as `Floor::leaf(d, into)`: <paramref name="Leaf"/>, as the checker proved its
/// declaration, made on <paramref name="Arguments"/>, its values in order, each passed as the leaf says. It answers the
/// union its declaration names, the syscall's result or the kernel's error number, which its caller matches.
/// </summary>
public sealed record KernelCall(KernelLeaf Leaf, IReadOnlyList<HirExpression> Arguments);
