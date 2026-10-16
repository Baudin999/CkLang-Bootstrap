using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the MIR of a checked program from its HIR alone: the entry function. No call lowers to MIR yet, so the entry
/// is the whole program.
/// </summary>
public static class MirBuilder
{
    /// <summary>Separates a symbol's parts. No identifier holds a `.`.</summary>
    private const string Part = ".";

    public static MirProgram Build(CheckedProgram program, Layouts layouts, HirFn entry, string entryModule)
    {
        var symbol = $"ck_{entryModule}{Part}{entry.Name.Text}";
        return new MirProgram([FunctionTranslation.Translate(symbol, entry, program, layouts)], symbol);
    }
}
