using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Reads every function declaration before any body: its parameter and result types, so a call may reach a function
/// declared later, and its module's functions, each named once, which are the outermost scope of every file of the
/// module.
/// </summary>
public static class FunctionDeclarations
{
    public static void Signatures(IEnumerable<FnDecl> functions, CheckedProgram program, TypeResolver resolver)
    {
        foreach (var fn in functions)
        {
            program.Results.Note(fn, resolver.ResolveStored(fn.Signature.Returns));
            foreach (var parameter in fn.Signature.Parameters.Parameters)
            {
                program.Stored.Note(parameter, resolver.ResolveParameter(parameter.Type!));
            }
        }
    }

    /// <summary>The functions of every module, by the module's name, across all its files, each named once.</summary>
    public static IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> Modules(IReadOnlyList<SourceFile> files) =>
        files.GroupBy(file => file.Module.Name.Text, StringComparer.Ordinal)
            .ToDictionary(module => module.Key, module => Once(module.Key, [.. module.SelectMany(file => file.Items.OfType<FnDecl>())]),
                StringComparer.Ordinal);

    public static FnDecl? Named(IReadOnlyList<FnDecl> functions, string name) => functions.FirstOrDefault(fn => fn.Name.Text == name);

    private static IReadOnlyList<FnDecl> Once(string module, IReadOnlyList<FnDecl> functions)
    {
        var twice = functions.Where((fn, index) => functions.Take(index).Any(earlier => earlier.Name.Text == fn.Name.Text)).FirstOrDefault();
        return twice is null
            ? functions
            : throw new DiagnosticException(twice.File, twice.Name.Span, $"the function `{twice.Name.Text}` is declared twice in `{module}`",
                "Give each function of a module its own name.");
    }
}
