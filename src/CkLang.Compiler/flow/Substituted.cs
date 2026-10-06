using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How a substituted call lowers: to the constant it <see cref="Folds"/> to, or as its leaf's expression with each
/// parameter read as its argument, except the parameters in <see cref="Slots"/>, whose argument lowers once into a slot.
/// </summary>
public sealed record Substituted(Int128? Folds, IReadOnlySet<Parameter> Slots);
