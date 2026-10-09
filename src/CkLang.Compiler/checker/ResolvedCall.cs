using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The function a call reaches, who answers it when the written callee does not say, and the value of each parameter
/// in order: a method on a value takes its receiver first. The first <see cref="Typed"/> values were typed to find the
/// function, so only the rest are fitted to their parameters. A generic function's call holds the type each of its
/// type parameters is pinned to in <see cref="Types"/>. A method a guard gives a type parameter, `t.area()`, is the
/// method of the trait in <see cref="Given"/>; it has no impl until a specialisation pins the type of its receiver, the
/// first argument, and then the one impl of the trait at that concrete type answers it. No table of methods is kept at
/// run time. A method found by its receiver holds the trait's declaration of it in <see cref="Declared"/>.
/// </summary>
public sealed record ResolvedCall(FnDecl Function, Provided? Through, IReadOnlyList<Expression> Arguments, int Typed)
{
    public IReadOnlyList<CkType> Types { get; init; } = [];

    public TraitDecl? Given { get; init; }

    public (TraitDecl Trait, FnDecl Method)? Declared { get; init; }

    /// <summary>
    /// Whether the parameter at <paramref name="index"/> is declared the trait's type parameter bare, which the receiver
    /// pinned: its value is exactly that type, never widened into it.
    /// </summary>
    public bool Pins(int index) =>
        Declared is var (trait, method)
        && method.Signature.Parameters.Parameters[index].Type is { Arguments: null, Function: null } type
        && type.Name.Text == trait.Generics!.Parameters[0].Name.Text;
}
