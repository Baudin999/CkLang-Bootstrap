using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Every function lowered on its own, the first time it is named: a function nothing calls, and each specialization
/// a wrapped call enters. A callee has one specialization per binding key: the first takes the name flow gave it, and
/// each further one adds its number, as in `sum.2`.
/// </summary>
public sealed class Specializations(IReadOnlyDictionary<FnDecl, string> modules, CheckedProgram program,
    NodeTable<CallExpression, CallDecision> flow, Layouts layouts)
{
    private const string Numbered = ".";

    private readonly List<(FnDecl Function, string Key)> _order = [];
    private readonly Dictionary<(FnDecl Function, string Key), IrFunction> _lowered = [];

    /// <summary>Every function lowered, in the order it was first named.</summary>
    public IReadOnlyList<IrFunction> Functions => [.. _order.Select(key => _lowered[key])];

    /// <summary>
    /// The specialization of <paramref name="function"/> that <paramref name="binding"/> enters, which flow named
    /// <paramref name="name"/>, or a function nothing calls, which has no binding, under its own name.
    /// </summary>
    public IrFunction Of(FnDecl function, string name, CallBinding? binding)
    {
        var key = (function, binding?.Key ?? string.Empty);
        if (_lowered.TryGetValue(key, out var lowered))
        {
            return lowered;
        }

        var count = _order.Count(made => made.Function == function);
        var named = count == 0 ? name : $"{name}{Numbered}{count + 1}";
        _order.Add(key);
        var symbol = ProgramLowering.Symbol(modules[function], named);
        return _lowered[key] = FunctionLowering.Lower(symbol, named, function, binding, program, flow, layouts, this);
    }
}
