using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers a checked project to IR: every function nothing calls, in source order, and every specialization their
/// wrapped calls enter. It places their regions in the image and names the entry.
/// </summary>
public static class ProgramLowering
{
    public static string Symbol(string module, string function) => $"ck_{module}_{function}";

    /// <summary>Every function nothing calls lowered, and with it every specialization a wrapped call enters.</summary>
    public static Specializations Specialize(IEnumerable<SourceFile> files, CheckedProgram program,
        NodeTable<CallExpression, CallDecision> flow, Layouts layouts)
    {
        var declared = files
            .SelectMany(file => file.Items.OfType<FnDecl>().Select(fn => (fn, Module: file.Module.Name.Text)))
            .ToList();
        var specializations = new Specializations(declared.ToDictionary(pair => pair.fn, pair => pair.Module), program, flow, layouts);
        foreach (var (fn, _) in declared.Where(pair => program.Calls.To(pair.fn).Count == 0))
        {
            specializations.Of(fn, fn.Name.Text, null);
        }

        return specializations;
    }

    public static IrProgram Lower(Specializations specializations, string entryModule, string entryFunction)
    {
        var functions = specializations.Functions;
        var image = Layouts.Image([.. functions.Select(function => function.Region)]);
        return new IrProgram(functions, Symbol(entryModule, entryFunction), image);
    }
}
