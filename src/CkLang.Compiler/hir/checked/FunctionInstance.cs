using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// One instance of a function, which the call graph answers and MIR builds once: its declaration at the concrete type
/// each of its type parameters stands for there, none for a function without them, and the instance each of its
/// parameters of type `Fn` calls, by the parameter's index, empty when no parameter is one. An instance of a
/// <see cref="Lambda"/> is that lambda's body at the types of the function it is written in, passed what that
/// function's instance was passed for each parameter of type `Fn` the lambda reads, and nothing for any other. Two
/// instances are one when their declaration, types, passed instances and lambda are equal. It answers a type written in
/// the function with each type parameter replaced, so no type parameter reaches MIR.
/// </summary>
public sealed record FunctionInstance(HirFn Function, IReadOnlyList<CkType> Types, IReadOnlyList<FunctionInstance?> Passed, HirLambda? Lambda = null)
{
    /// <summary>The instance passed for each parameter of type `Fn`, by the parameter's index; empty when none is passed one.</summary>
    public IReadOnlyList<FunctionInstance?> Passed { get; init; } = Passed.Any(each => each is not null) ? Passed : [];

    /// <summary>The one instance of <paramref name="function"/>, which has no type parameter and no parameter of type `Fn`.</summary>
    public static FunctionInstance Of(HirFn function) => new(function, [], []);

    /// <summary>
    /// This instance with each of its types, and of the instances passed to it, as what it is, so whichever call reaches
    /// it first, its parts print the same: `i64` where a call wrote `Int`.
    /// </summary>
    public FunctionInstance Identity => this with { Types = [.. Types.Select(TypeIdentity.Of)], Passed = [.. Passed.Select(passed => passed?.Identity)] };

    /// <summary>
    /// How deep this instance lies in the recursion that makes it: 1, and one more for each lambda of its own function
    /// nested, one inside the next, in what it was passed, as `wrap(x =&gt; f(x) + 1, n - 1)` passes the lambda of the
    /// level above. A lambda that reads a parameter of type `Fn` is at the depth of the instance that writes it. Each
    /// lambda nested so was written by another frame of the function still live above this one, so the chain runs at
    /// least this many levels of the function when it runs this instance.
    /// </summary>
    public int Depth => 1 + Wrapped(this);

    /// <summary>
    /// The most lambdas of this instance's function nested one inside the next in what <paramref name="instance"/> was
    /// passed.
    /// </summary>
    private int Wrapped(FunctionInstance instance)
    {
        var most = 0;
        foreach (var passed in instance.Passed)
        {
            if (passed is null)
            {
                continue;
            }

            var wrapped = Wrapped(passed);
            if (passed.Lambda is not null && passed.Function == Function)
            {
                wrapped++;
            }

            most = Math.Max(most, wrapped);
        }

        return most;
    }

    /// <summary><paramref name="type"/>, written in the function, with each type parameter replaced by the type it stands for here.</summary>
    public CkType Concrete(CkType type) => Substitution.Of(type, Function, Types);

    public bool Equals(FunctionInstance? other) =>
        other is not null && other.Function == Function && other.Lambda == Lambda && other.Types.SequenceEqual(Types) && other.Passed.SequenceEqual(Passed);

    public override int GetHashCode() =>
        Passed.Aggregate(Types.Aggregate(HashCode.Combine(Function, Lambda), HashCode.Combine), (hash, passed) => HashCode.Combine(hash, passed));
}
