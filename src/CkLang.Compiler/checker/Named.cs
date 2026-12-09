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

    /// <summary>
    /// The name <paramref name="symbol"/> declares when a construct may bind it to a slot of a list where it lies, a
    /// `for`'s element or a pattern's binding, or null.
    /// </summary>
    public static IHirElement? Element(Symbol? symbol) => Local(symbol) as IHirElement;

    /// <summary>The field of a mock's state <paramref name="symbol"/> declares, or null.</summary>
    public static HirStateField? StateField(Symbol? symbol) => (symbol as StateFieldSymbol)?.Field;

    /// <summary>
    /// Whether <paramref name="symbol"/> is a `let mut`, of a function or of a mock's state, or a mut parameter, which
    /// `mut … with` writes.
    /// </summary>
    public static bool Mutable(Symbol? symbol) => Let(symbol) is { Mut: not null } || StateField(symbol) is { Mut: not null } || MutParameter(symbol) is not null;

    /// <summary>The mut parameter <paramref name="symbol"/> declares, which writes the place its call passes, or null.</summary>
    public static HirValueParameter? MutParameter(Symbol? symbol) => Parameter(symbol) is HirValueParameter { Mut: not null } parameter ? parameter : null;

    /// <summary>
    /// <paramref name="symbol"/> when its value never changes in its scope, a parameter without `mut`, a pattern's
    /// binding or a `let` without `mut`, which a test of the name narrows; else null.
    /// </summary>
    public static Symbol? Fixed(Symbol? symbol)
    {
        if (MutParameter(symbol) is not null)
        {
            return null;
        }

        if (symbol is ParameterSymbol or BindingSymbol)
        {
            return symbol;
        }

        if (Let(symbol) is { Mut: null })
        {
            return symbol;
        }

        return null;
    }

    /// <summary>
    /// The constant <paramref name="node"/> reads: an expression that reads one, or a size of a type that names one, as
    /// `cells` of `List&lt;Bool, size: cells&gt;`; null for any other node.
    /// </summary>
    public static HirConst? Constant(HirNode node)
    {
        if (node is HirNamedType named)
        {
            return Constant(named);
        }

        if (node is HirExpression expression)
        {
            return Constant(expression);
        }

        return null;
    }

    /// <summary>
    /// The constant a size of a type names, as `cells` of `List&lt;Bool, size: cells&gt;` or `Life::cells`, which the
    /// resolver bound to it; null for a type of any kind.
    /// </summary>
    public static HirConst? Constant(HirNamedType size) => (size.Symbol.Value as ConstSymbol)?.Const;

    /// <summary>
    /// The constant <paramref name="expression"/> reads: a name, `four`, or a path,
    /// `Physics::mu`, that the resolver bound to a constant; null for any other expression.
    /// </summary>
    public static HirConst? Constant(HirExpression expression)
    {
        if (expression is HirName name)
        {
            var bound = name.Symbol.Value;
            if (bound is OpenVariantSymbol open)
            {
                bound = open.Scoped;
            }

            return (bound as ConstSymbol)?.Const;
        }

        if (expression is HirPath path)
        {
            return (path.Segments[^1].Symbol.Value as ConstSymbol)?.Const;
        }

        return null;
    }

    /// <summary>Whether <paramref name="expression"/> is a name or a path the resolver refused, which names nothing.</summary>
    public static bool Unresolved(HirExpression expression)
    {
        if (expression is HirName name)
        {
            return name.Symbol.Value is UnresolvedSymbol;
        }

        if (expression is HirPath path)
        {
            return path.Segments[^1].Symbol.Value is UnresolvedSymbol;
        }

        return false;
    }

    /// <summary>
    /// The value <paramref name="expression"/>, read in <paramref name="phase"/>, holds at every read: that of a `let`
    /// without `mut` it names, or of the constant it reads; else null.
    /// </summary>
    public static HirExpression? Held(HirExpression expression, HirPhase phase)
    {
        if (Constant(expression) is { } constant)
        {
            return constant.Value;
        }

        if (Let(Of(expression, phase)) is { Mut: null } let)
        {
            return let.Binding.Value;
        }

        return null;
    }

    /// <summary>
    /// The value expression of the field <paramref name="expression"/> reads when it is a field, through any chain of
    /// fields, of a constant whose value is a record literal: the part of the literal that names it. Null for any other
    /// read, a field of a local among them, which may change.
    /// </summary>
    public static HirExpression? ConstantPart(HirExpression expression)
    {
        if (expression is not HirField field)
        {
            return null;
        }

        if (ConstantValue(field.Target) is not HirRecord record)
        {
            return null;
        }

        return record.Fields.FirstOrDefault(part => part.Name.Text == field.Name.Text)?.Value;
    }

    /// <summary>The literal <paramref name="expression"/> holds when it reads a constant, or a part of one; else null.</summary>
    private static HirExpression? ConstantValue(HirExpression expression)
    {
        var value = Constant(expression)?.Value ?? ConstantPart(expression);
        while (value is not null && Constant(value) is { } constant)
        {
            value = constant.Value;
        }

        return value;
    }

    /// <summary>The node that declares the local <paramref name="symbol"/> refers to, which holds its type, or null for any other symbol.</summary>
    public static HirNode? Local(Symbol? symbol) =>
        symbol is ParameterSymbol parameter ? parameter.Parameter
        : symbol is LocalSymbol local ? local.Let.Binding
        : symbol is LoopVariableSymbol variable ? variable.Variable
        : (symbol as BindingSymbol)?.Declaration;

    /// <summary>
    /// The node that declares what <paramref name="symbol"/> names when a body reads or writes it: a local, or a field of
    /// a mock's state. Null for any other symbol.
    /// </summary>
    public static HirNode? Declaring(Symbol? symbol)
    {
        if (Local(symbol) is { } local)
        {
            return local;
        }

        return StateField(symbol);
    }
}
