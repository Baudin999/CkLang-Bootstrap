using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a name refers to, by the symbol the resolver wrote for it, closed where only types settle it: a bare name
/// that builds a variant names that variant, and one that does not names what the scope binds it to. The checker asks
/// here what a name refers to, and nowhere else.
/// </summary>
public static class Named
{
    /// <summary>
    /// The declaration <paramref name="expression"/> names when it is a bare name, read in <paramref name="phase"/>, or
    /// null: a function, a parameter, a `let`, a loop variable, a pattern's binding, or the variant it builds.
    /// </summary>
    public static Symbol? Of(HirExpression expression, HirPhase phase) => expression is HirName name ? Of(name, phase) : null;

    public static Symbol? Of(HirName name, HirPhase phase) =>
        name.Symbol.Value is OpenVariantSymbol open
            ? name.Builds.Read(phase) is { Declaration: HirVariant built } ? open.Candidates.First(candidate => candidate.Variant == built) : open.Scoped
            : name.Symbol.Value is UnresolvedSymbol ? null
            : name.Symbol.Value;

    /// <summary>The function <paramref name="symbol"/> declares, or null.</summary>
    public static HirFn? Function(Symbol? symbol) => (symbol as FunctionSymbol)?.Function;

    /// <summary>The value parameter <paramref name="symbol"/> declares, of a function or of a lambda, or null.</summary>
    public static HirLocalParameter? Parameter(Symbol? symbol) => (symbol as ParameterSymbol)?.Parameter;

    /// <summary>The `let` <paramref name="symbol"/> declares, with `mut` or without, or null.</summary>
    public static HirLet? Let(Symbol? symbol) => (symbol as LocalSymbol)?.Let;

    /// <summary>The loop variable <paramref name="symbol"/> declares, of a `for`, or null.</summary>
    public static HirLoopVariable? LoopVariable(Symbol? symbol) => (symbol as LoopVariableSymbol)?.Variable;

    /// <summary>Whether <paramref name="symbol"/> is a `let mut`, which `mut … with` writes.</summary>
    public static bool Mutable(Symbol? symbol) => Let(symbol) is { Mut: not null };

    /// <summary>
    /// <paramref name="symbol"/> when its value never changes in its scope, a parameter, a pattern's binding or a `let`
    /// without `mut`, which a test of the name narrows; else null.
    /// </summary>
    public static Symbol? Fixed(Symbol? symbol) => symbol is ParameterSymbol or BindingSymbol || Let(symbol) is { Mut: null } ? symbol : null;

    /// <summary>The value a `let` without `mut` holds at every read of a name of <paramref name="symbol"/>, or null.</summary>
    public static HirExpression? Held(Symbol? symbol) =>
        Let(symbol) is { Mut: null } let ? let.Binding.Value : (symbol as ConstSymbol)?.Const.Value;

    /// <summary>The constant <paramref name="path"/>, `Module::name`, reads, or null for any other path.</summary>
    public static HirConst? Constant(HirPath path) => (path.Segments[^1].Symbol.Value as ConstSymbol)?.Const;

    /// <summary>The node that declares the local <paramref name="symbol"/> refers to, which holds its type, or null for any other symbol.</summary>
    public static HirNode? Local(Symbol? symbol) =>
        symbol is ParameterSymbol parameter ? parameter.Parameter
        : symbol is LocalSymbol local ? local.Let.Binding
        : symbol is LoopVariableSymbol variable ? variable.Variable
        : (symbol as BindingSymbol)?.Declaration;
}
