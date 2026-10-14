using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Every function lowered on its own, the first time it is named: the entry, and each specialization a wrapped call
/// enters. A callee has one specialization per binding key and, when it is generic, per concrete type of its type
/// parameters: the first takes the callee's name, and each further one adds its number, as in `sum.2`. It keeps which specializations each wrapped call entered. One <see cref="NameTable"/>
/// serves every lowering, since a specialization lowers while the call that enters it does, inside the functions
/// open there, and a lambda passed to it reads their names.
/// </summary>
public sealed class Specializations(IReadOnlyDictionary<HirFn, string> modules, CheckedProgram program,
    IReadOnlyDictionary<CallSite, CallDecision> flow, Layouts layouts)
{
    private const string Numbered = ".";

    private readonly List<SpecializationKey> _order = [];
    private readonly Dictionary<SpecializationKey, IrFunction> _lowered = [];
    private readonly Dictionary<CallSite, List<string>> _entered = new(ReferenceEqualityComparer.Instance);
    private readonly NameTable _names = new();

    public IReadOnlyList<IrFunction> Functions => [.. _order.Select(key => _lowered[key])];

    /// <summary>
    /// The names of the specializations <paramref name="site"/> entered, in the order lowering met them: more than one
    /// when the call lies in a function lowered more than once, and none when it does not wrap.
    /// </summary>
    public IReadOnlyList<string> Entered(CallSite site) => _entered.TryGetValue(site, out var names) ? names : [];

    /// <summary>The specialization of the callee of <paramref name="site"/> that it enters under <paramref name="binding"/>.</summary>
    public IrFunction Enter(CallSite site, CallBinding binding)
    {
        var function = Of(site.Callee, binding);
        var names = _entered.TryGetValue(site, out var entered) ? entered : _entered[site] = [];
        if (!names.Contains(function.Region.Function))
        {
            names.Add(function.Region.Function);
        }

        return function;
    }

    /// <summary>
    /// The specialization of <paramref name="function"/> that <paramref name="binding"/> enters, or the entry, which has
    /// no binding.
    /// </summary>
    public IrFunction Of(HirFn function, CallBinding? binding)
    {
        var key = new SpecializationKey(function, binding?.Types ?? [], binding?.Key(layouts) ?? string.Empty);
        if (_lowered.TryGetValue(key, out var lowered))
        {
            return lowered;
        }

        var count = _order.Count(made => made.Function == function);
        var named = count == 0 ? function.Name.Text : $"{function.Name.Text}{Numbered}{count + 1}";
        _order.Add(key);
        var symbol = ProgramLowering.Symbol(modules[function], named);
        return _lowered[key] = FunctionLowering.Lower(symbol, named, function, binding, program, flow, layouts, this, _names);
    }
}
