using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The function a call reaches, who answers it when the written callee does not say, and the value of each parameter
/// in order: a method on a value takes its receiver first. The first <see cref="Typed"/> values were typed to find the
/// function, so only the rest are fitted to their parameters. A generic function's call holds the type each of its
/// type parameters is pinned to in <see cref="Types"/>. A method a guard gives a type parameter, `t.area()`, is the
/// method of the trait in <see cref="Given"/>; it has no impl until a specialisation pins the type of its receiver, the
/// first argument, and then the one impl of the trait at that concrete type answers it. No table of methods is kept at
/// run time.
/// </summary>
public sealed record ResolvedCall(FnDecl Function, Provided? Through, IReadOnlyList<Expression> Arguments, int Typed)
{
    public IReadOnlyList<CkType> Types { get; init; } = [];

    public TraitDecl? Given { get; init; }
}
