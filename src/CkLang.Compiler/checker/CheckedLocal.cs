using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A `let` of a checked function that is not generic, in source order, for the layout report, and the type its binding
/// holds. A generic function's locals have a type per specialization, which the report shows in each specialization's
/// region.
/// </summary>
public sealed record CheckedLocal(HirFn Function, HirLet Declaration, CkType Type)
{
    public Token Name => Declaration.Binding.Name;

    /// <summary>`function.local`, the name a layout report gives it.</summary>
    public string QualifiedName => $"{Function.Name.Text}.{Name.Text}";
}
