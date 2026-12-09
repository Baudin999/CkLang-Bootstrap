using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// The door a literal goes through into a newtype: <see cref="From"/>, the `from` of <see cref="Impl"/>, the impl of the
/// stdlib's `Literal` at the newtype, its own or the one it inherits from its representation, at <see cref="Types"/>,
/// one per type parameter of the impl. It takes the literal as <see cref="Takes"/> and answers
/// <see cref="Answers"/>, whose side <see cref="Side"/> is the value the literal stands for; every other side is an
/// error, which refuses the literal. The compiler runs it while compiling, on the literal alone.
/// </summary>
public sealed record Door(HirImpl Impl, HirFn From, IReadOnlyList<CkType> Types, IntegerType Takes, UnionType Answers, CkType Side);
