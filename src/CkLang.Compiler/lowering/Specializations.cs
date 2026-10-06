using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Every function lowered on its own: a function nothing calls, and each specialization a wrapped call enters, lowered
/// the first time a call names it. Flow names the specialization; this only lowers it once.
/// </summary>
public sealed class Specializations(IReadOnlyDictionary<FnDecl, string> modules, CheckedProgram program, FlowPlan flow,
    Layouts layouts)
{
    private readonly Dictionary<string, int> _bySymbol = new(StringComparer.Ordinal);
    private readonly List<IrFunction?> _functions = [];

    /// <summary>Every function lowered, in the order it was first named.</summary>
    public IReadOnlyList<IrFunction> Functions =>
        [.. _functions.Select(function => function ?? throw new InvalidOperationException("a specialization is still being lowered"))];

    /// <summary>The specialization <paramref name="name"/> of <paramref name="function"/>, lowered when first named.</summary>
    public IrFunction Of(FnDecl function, string name)
    {
        var symbol = ProgramLowering.Symbol(modules[function], name);
        if (_bySymbol.TryGetValue(symbol, out var made))
        {
            return _functions[made] ?? throw new InvalidOperationException($"`{name}` is entered while it is being lowered");
        }

        var index = _functions.Count;
        _bySymbol[symbol] = index;
        _functions.Add(null);
        return (_functions[index] = FunctionLowering.Lower(symbol, name, function, program, flow, layouts, this))!;
    }
}
