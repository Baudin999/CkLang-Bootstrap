using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers a checked project to IR: every function without parameters, in source order, and every specialization its
/// calls reach. It places their regions in the image and names the entry.
/// </summary>
public static class ProgramLowering
{
    public static string Symbol(string module, string function) => $"ck_{module}_{function}";

    public static IrProgram Lower(IEnumerable<SourceFile> files, string entryModule, string entryFunction,
        CheckedProgram program, Layouts layouts)
    {
        var declared = files
            .SelectMany(file => file.Items.OfType<FnDecl>().Select(fn => (fn, Module: file.Module.Name.Text)))
            .ToList();
        var specializations = new Specializations(declared.ToDictionary(pair => pair.fn, pair => pair.Module), program, layouts);
        foreach (var (fn, _) in declared.Where(pair => pair.fn.Signature.Parameters.Parameters.Count == 0))
        {
            specializations.Of(fn, []);
        }

        var functions = specializations.Functions;
        var image = Layouts.Image([.. functions.Select(function => function.Region)]);
        return new IrProgram(functions, Symbol(entryModule, entryFunction), image);
    }
}
