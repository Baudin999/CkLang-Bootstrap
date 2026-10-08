using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The function a call reaches, who answers it when the written callee does not say, and the value of each parameter
/// in order: a method on a value takes its receiver first. The first <see cref="Typed"/> values were typed to find the
/// function, so only the rest are fitted to their parameters. A generic function's call holds the type each of its
/// type parameters is pinned to in <see cref="Types"/>. A method its guard gives a type parameter is the trait's method,
/// and its <see cref="Dispatch"/> says how each specialisation finds its impl.
/// </summary>
public sealed record ResolvedCall(FnDecl Function, Provided? Through, IReadOnlyList<Expression> Arguments, int Typed)
{
    public IReadOnlyList<CkType> Types { get; init; } = [];

    public Dispatch? Dispatch { get; init; }
}
