using CkLang.Compiler.Ir;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>Lowers every function of a checked project to IR and names the entry.</summary>
public static class ProgramLowering
{
    public static string Symbol(string module, string function) => $"ck_{module}_{function}";

    public static IrProgram Lower(IEnumerable<SourceFile> files, string entryModule, string entryFunction)
    {
        var functions = files
            .SelectMany(file => file.Items.OfType<FnDecl>().Select(fn => (file.Module.Name.Text, fn)))
            .Select(pair => FunctionLowering.Lower(Symbol(pair.Text, pair.fn.Name.Text), pair.fn))
            .ToList();
        return new IrProgram(functions, Symbol(entryModule, entryFunction));
    }
}
