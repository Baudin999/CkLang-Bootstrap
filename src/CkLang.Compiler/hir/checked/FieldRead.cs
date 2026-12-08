using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// `bar: b` of `Foo&lt;bar: b&gt;` in a parameter's type: the field <see cref="Field"/> of <see cref="Trait"/> that the type
/// <see cref="Of"/> has, a type parameter of the function or a type, which the impl of the trait at that type fixes,
/// and <see cref="Value"/>, what the function reads it as: a value parameter of the function, as `b`, which a call pins
/// to the value the impl fixes, or a value it is known to be, which constrains. It is read at <see cref="At"/>.
/// </summary>
public sealed record FieldRead(CkType Of, HirTrait Trait, HirTypeParameter Field, CkType Value, HirSpan At)
{
    /// <summary>Whether it reads what <paramref name="other"/> reads, wherever each is written.</summary>
    public bool Reads(FieldRead other) => Of == other.Of && Field == other.Field && Value == other.Value;
}
