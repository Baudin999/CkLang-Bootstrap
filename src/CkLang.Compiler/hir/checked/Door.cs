using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// The door a literal goes through into its type: <see cref="From"/>, the `from` of <see cref="Impl"/>, the impl of the
/// stdlib's `Literal` at the type, its own or the one a newtype inherits from its representation, at
/// <see cref="Types"/>, one per type parameter of the impl. It takes the literal's body as <see cref="Takes"/>, an
/// integer type or the stdlib's `Decimal`, and answers <see cref="Answers"/>: <see cref="Side"/>, the value the literal
/// stands for, alone, or a union whose every other side is an error, which refuses the literal. The compiler runs it
/// while compiling, on the literal alone.
/// </summary>
public sealed record Door(HirImpl Impl, HirFn From, IReadOnlyList<CkType> Types, CkType Takes, CkType Answers, CkType Side);
