using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// What one specialization is: its function, the concrete type of each type parameter, compared by the types' own
/// equality so `id` at `Int` is `id` at `i64`, and the binding key of the places it binds.
/// </summary>
public sealed record SpecializationKey(FnDecl Function, IReadOnlyList<CkType> Types, string Binding)
{
    public bool Equals(SpecializationKey? other) =>
        other is not null && other.Function == Function && other.Types.SequenceEqual(Types) && other.Binding == Binding;

    public override int GetHashCode() => Types.Aggregate(HashCode.Combine(Function, Binding), HashCode.Combine);
}
