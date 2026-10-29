namespace CkLang.Compiler.Mir;

/// <summary>
/// Where the source declares a function: in a unit of the stdlib or a module of the project, the module's name, the
/// impl it is a method of, counted from 0 in source order across the module's files, or null for a function of the
/// module, the trait that impl answers as the source writes it, as `Area&lt;Rect&gt;`, or null for a function of the module,
/// and its own name. An instance of a function with type parameters is counted from 0 among its declaration's
/// instances in <see cref="Instance"/>, null for a function without them; a function with a parameter of type `Fn` is
/// counted the same way. An instance of a lambda bears the name of the function it is written in and is counted from 0
/// among the instances of that function's lambdas in <see cref="Lambda"/>, null for a function.
/// </summary>
public sealed record MirFunctionName(bool InStdlib, string Module, int? Impl, string? Trait, string Name)
{
    public int? Instance { get; init; }

    public int? Lambda { get; init; }
}
