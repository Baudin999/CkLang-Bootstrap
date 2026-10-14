using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// What a name means: the <see cref="Slot"/> or place it lies in, the <see cref="Argument"/> a substituted parameter
/// reads, or what a parameter of type `Fn` binds, in <see cref="Passed"/>. Exactly one is set.
/// </summary>
public sealed record NameMeaning(LoweredValue.Placed? Slot, HirExpression? Argument, FnBinding? Passed);
