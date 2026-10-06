using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Every function lowered, once per binding of its parameters. A call does not copy its arguments: it binds each
/// parameter to the caller's place of the argument, and the callee is lowered specialized to those places. Every call
/// that binds the same places shares one specialization, and each specialization has its own region for its locals.
/// A function without parameters has one binding, the empty one.
/// </summary>
public sealed class Specializations(IReadOnlyDictionary<FnDecl, string> modules, CheckedProgram program, Layouts layouts)
{
    private readonly List<(FnDecl Function, IReadOnlyList<LoweredValue> Binding, string Symbol)> _made = [];
    private readonly List<IrFunction?> _functions = [];

    /// <summary>Every specialization, in the order the first call to it was met.</summary>
    public IReadOnlyList<IrFunction> Functions =>
        [.. _functions.Select(function => function ?? throw new InvalidOperationException("a specialization is still being lowered"))];

    /// <summary>
    /// The symbol of <paramref name="function"/> specialized to <paramref name="binding"/>, one value per parameter in
    /// the places of the caller, lowered now when no call bound those places before.
    /// </summary>
    public string Of(FnDecl function, IReadOnlyList<LoweredValue> binding)
    {
        var made = _made.Where(entry => entry.Function == function).ToList();
        if (made.FirstOrDefault(entry => entry.Binding.SequenceEqual(binding)) is { Symbol: { } symbol })
        {
            return symbol;
        }

        var name = made.Count == 0 ? function.Name.Text : $"{function.Name.Text}#{made.Count + 1}";
        var root = ProgramLowering.Symbol(modules[function], function.Name.Text);
        var specialized = made.Count == 0 ? root : $"{root}_{made.Count + 1}";
        var index = _functions.Count;
        _made.Add((function, binding, specialized));
        _functions.Add(null);
        _functions[index] = FunctionLowering.Lower(specialized, name, function, binding, program, layouts, this);
        return specialized;
    }
}
