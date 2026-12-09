using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// What an argument passes to a parameter of type `Fn`, which no pointer carries: a lambda written there, a function
/// by its name, or a parameter of type `Fn` of the caller passed on. The cases are closed.
/// </summary>
public abstract record Passing
{
    private Passing()
    {
    }

    /// <summary>A lambda written as the argument, whose body runs where the parameter is called.</summary>
    public sealed record Lambda(HirLambda Written) : Passing;

    /// <summary>
    /// A function passed by its name, at <see cref="Types"/>, the type each of its type parameters stands for where it
    /// is passed, as `A` of `fn id(x: A) -&gt; A` passed as `Fn(Int) -&gt; Int`; none where it has none.
    /// </summary>
    public sealed record Function(HirFn Named, IReadOnlyList<CkType> Types) : Passing
    {
        /// <summary>The instance of <see cref="Named"/> it passes: at its types, which no function passed to it adds to.</summary>
        public FunctionInstance Instance => new FunctionInstance(Named, Types, []).Identity;
    }

    /// <summary>
    /// A parameter of type `Fn` of the caller, a function's or a lambda's, passed on: whatever the caller was passed for
    /// it.
    /// </summary>
    public sealed record On(HirLocalParameter Parameter) : Passing;
}
