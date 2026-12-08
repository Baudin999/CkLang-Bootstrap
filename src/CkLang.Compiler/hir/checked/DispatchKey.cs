using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// The concrete types a deferred trait call finds its impl by in one specialisation of its caller: the receiver's type
/// of `t.area()`, a method a guard gives, or each type of `Mailbox&lt;A, M&gt;::post(m)`, a trait its caller names by
/// its own type parameters. Two keys are one when their types are, in order.
/// </summary>
public sealed record DispatchKey(IReadOnlyList<CkType> Types)
{
    public bool Equals(DispatchKey? other) => other is not null && other.Types.SequenceEqual(Types);

    public override int GetHashCode() => Types.Aggregate(Types.Count, HashCode.Combine);

    public override string ToString() => string.Join(", ", Types);
}
