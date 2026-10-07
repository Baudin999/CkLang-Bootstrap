using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers a checked project to IR from its entry: the entry and every specialization a wrapped call it reaches enters.
/// A function the entry never reaches, such as a provider the config file did not choose, is never emitted. It places
/// their regions in the image and names the entry.
/// </summary>
public static class ProgramLowering
{
    /// <summary>An impl's methods take the symbols of a module of their own, numbered by the impl, as in `ck_Main_impl0_twice`.</summary>
    private const string ImplSymbol = "_impl";

    public static string Symbol(string module, string function) => $"ck_{module}_{function}";

    public static Specializations Specialize(IEnumerable<SourceFile> files, FnDecl entry, CheckedProgram program,
        IReadOnlyDictionary<CallSite, CallDecision> flow, Layouts layouts)
    {
        var modules = files
            .SelectMany(file => file.Items.OfType<FnDecl>().Select(fn => (fn, Module: file.Module.Name.Text)))
            .Concat(files.SelectMany(file => file.Items.OfType<ImplDecl>().Select(impl => (impl, Module: file.Module.Name.Text)))
                .SelectMany((pair, index) => pair.impl.Methods.Select(fn => (fn, Module: $"{pair.Module}{ImplSymbol}{index}"))))
            .ToDictionary(pair => pair.fn, pair => pair.Module);
        var specializations = new Specializations(modules, program, flow, layouts);
        specializations.Of(entry, null);
        return specializations;
    }

    public static IrProgram Lower(Specializations specializations, string entryModule, string entryFunction)
    {
        var functions = specializations.Functions;
        var image = Layouts.Image([.. functions.Select(function => function.Region)]);
        return new IrProgram(functions, Symbol(entryModule, entryFunction), image);
    }
}
