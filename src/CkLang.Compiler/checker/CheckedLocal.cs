using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A `let` of a checked function that is not generic, in source order, for the layout report: the function, the lambda
/// in it whose body holds the `let`, or null for one of the function's own body, and the type its binding holds. A
/// generic function's locals have a type per instance, which the report shows in each instance's frame.
/// </summary>
public sealed record CheckedLocal(HirFn Function, HirLambda? Lambda, HirLet Declaration, CkType Type)
{
    public Token Name => Declaration.Binding.Name;
}
