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
            var within = resolver.Within(fn);
            program.Results.Note(fn, within.ResolveStored(fn.Signature.Returns));
            foreach (var parameter in fn.Signature.Parameters.Parameters)
            {
                program.Stored.Note(parameter, within.ResolveParameter(parameter.Type!));
            }

            RequirePinned(fn, program);
        }
    }

    /// <summary>
    /// Each type parameter of <paramref name="fn"/> is in the type of a parameter that takes a value, never written at
    /// a call: a call pins it from the argument there.
    /// </summary>
    private static void RequirePinned(FnDecl fn, CheckedProgram program)
    {
        var pinned = fn.Signature.Parameters.Parameters.Select(program.Stored.Of).Where(Substitution.Pins)
            .SelectMany(Substitution.Parameters).Select(parameter => parameter.Index).ToHashSet();
        var loose = (fn.Signature.Generics?.Parameters ?? []).Where((_, index) => !pinned.Contains(index)).FirstOrDefault();
        if (loose is not null)
        {
            throw new DiagnosticException(loose.File, loose.Name.Span,
                $"`{loose.Name.Text}` is the type of no parameter of `{fn.Name.Text}`, so no call can pin it",
                $"A call never writes a type argument; it pins `{loose.Name.Text}` from what it passes. Give a parameter that type, as in `fn {fn.Name.Text}<{loose.Name.Text}>(value: {loose.Name.Text})`.",
                code: ErrorCodes.CannotInfer);
        }
    }

    /// <summary>The functions of every module, by the module's name, across all its files, each named once.</summary>
    public static IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> Modules(IReadOnlyList<SourceFile> files) =>
        files.GroupBy(file => file.Module.Name.Text, StringComparer.Ordinal)
            .ToDictionary(module => module.Key, module => Once(module.Key, [.. module.SelectMany(file => file.Kinds.Fns)]),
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
