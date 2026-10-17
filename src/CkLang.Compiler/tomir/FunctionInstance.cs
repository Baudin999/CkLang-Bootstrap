using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// One function as MIR builds it: its declaration at the concrete type each of its type parameters stands for there,
/// none for a function without them. Two instances are one when their declaration and types are equal. It is the one
/// place tomir reads a type the checker wrote, and answers it with each type parameter replaced, so no type parameter
/// reaches MIR.
/// </summary>
public sealed record FunctionInstance(HirFn Function, IReadOnlyList<CkType> Types)
{
    /// <summary><paramref name="type"/>, written in the function, with each type parameter replaced by the type it stands for here.</summary>
    public CkType Concrete(CkType type) => Substitution.Of(type, Function, Types);

    /// <summary>The concrete type of <paramref name="expression"/>, written in the function.</summary>
    public CkType TypeOf(CheckedProgram program, HirExpression expression) => Concrete(program.TypeOf(expression));

    /// <summary>The concrete type the local <paramref name="local"/>, declared in the function, holds.</summary>
    public CkType StoredOf(CheckedProgram program, HirNode local) => Concrete(program.StoredOf(local));

    /// <summary>
    /// The record or variant <paramref name="declared"/>, which the checker named in the function, as it is here: a
    /// variant of `Option&lt;T&gt;` the variant of the instance of `Option` it is at; null for null.
    /// </summary>
    public CheckedRecord? Concrete(CheckedProgram program, CheckedRecord? declared) =>
        declared is null ? null : program.Records.Find((RecordType)Concrete(declared.Type));

    /// <summary>The type the function returns here.</summary>
    public CkType Result(CheckedProgram program) => Concrete(program.Read(Function.Signature.Result));

    public bool Equals(FunctionInstance? other) => other is not null && other.Function == Function && other.Types.SequenceEqual(Types);

    public override int GetHashCode() => Types.Aggregate(Function.GetHashCode(), HashCode.Combine);
}
