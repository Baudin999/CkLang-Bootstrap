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
    public static void Signatures(IEnumerable<FnDecl> functions, CheckedProgram program, TypeResolver resolver, TraitRoster roster)
    {
        foreach (var fn in functions)
        {
            var within = resolver.Within(fn, roster.Traits);
            program.Results.Note(fn, within.ResolveStored(fn.Signature.Returns));
            foreach (var parameter in fn.Signature.Parameters.Parameters)
            {
                program.Stored.Note(parameter, within.ResolveParameter(parameter.Type!));
            }

            RequirePinned(fn, resolver.TypeParameters(fn), program);
        }
    }

    /// <summary>
    /// Each type parameter of <paramref name="fn"/> is reached by the type of a parameter, never written at a call: a
    /// call pins it from the argument there.
    /// </summary>
    private static void RequirePinned(FnDecl fn, IReadOnlyList<Parameter> generics, CheckedProgram program)
    {
        var pinned = fn.Signature.Parameters.Parameters.Select(parameter => Substitution.Reached(program.Stored.Of(parameter))?.Index)
            .ToHashSet();
        var loose = generics.Where((_, index) => !pinned.Contains(index)).FirstOrDefault();
        if (loose is not null)
        {
            throw new DiagnosticException(loose.File, loose.Name.Span,
                $"`{loose.Name.Text}` is the type of no parameter of `{fn.Name.Text}`, so no call can pin it",
                $"A call never writes a type argument; it pins `{loose.Name.Text}` from what it passes. Give a parameter that type, as in `fn {fn.Name.Text}<{loose.Name.Text}>(value: {loose.Name.Text})`.",
                code: ErrorCodes.CannotInfer);
        }
    }

    /// <summary>Each of <paramref name="functions"/> declares each of its parameters once.</summary>
    public static void RequireOnce(IEnumerable<FnDecl> functions)
    {
        foreach (var fn in functions)
        {
            RequireOnce($"`{fn.Name.Text}`", fn.Signature.Parameters.Parameters);
        }
    }

    /// <summary>
    /// <paramref name="owner"/>, a function or a lambda, declares each of <paramref name="parameters"/> once; the second
    /// of a name is refused.
    /// </summary>
    public static void RequireOnce(string owner, IReadOnlyList<Parameter> parameters)
    {
        var twice = parameters.Where((parameter, index) => parameters.Take(index).Any(earlier => earlier.Name.Text == parameter.Name.Text)).FirstOrDefault();
        if (twice is not null)
        {
            throw new DiagnosticException(twice.File, twice.Name.Span, $"{owner} declares the parameter `{twice.Name.Text}` twice",
                "Give each parameter its own name.", code: ErrorCodes.DuplicateBinding);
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
