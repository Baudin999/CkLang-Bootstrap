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
    /// <summary>
    /// Notes each function's result type and each parameter's stored type. A parameter and a result are scalars so far.
    /// </summary>
    public static void Signatures(IEnumerable<FnDecl> functions, CheckedProgram program, TypeResolver resolver)
    {
        foreach (var fn in functions)
        {
            program.Results.Note(fn, Scalar(resolver, fn.Signature.Returns, $"`{fn.Name.Text}` returns"));
            foreach (var parameter in fn.Signature.Parameters.Parameters)
            {
                program.Stored.Note(parameter, Scalar(resolver, parameter.Type!, $"the parameter `{parameter.Name.Text}` is"));
            }
        }
    }

    /// <summary>The functions of the module <paramref name="file"/> belongs to, across all its files, each named once.</summary>
    public static IReadOnlyList<FnDecl> Module(SourceFile file, IReadOnlyList<SourceFile> files)
    {
        var module = file.Module.Name.Text;
        var functions = files.Where(other => other.Module.Name.Text == module).SelectMany(other => other.Items.OfType<FnDecl>()).ToList();
        var twice = functions.Where((fn, index) => functions.Take(index).Any(earlier => earlier.Name.Text == fn.Name.Text)).FirstOrDefault();
        return twice is null
            ? functions
            : throw new DiagnosticException(twice.File, twice.Name.Span, $"the function `{twice.Name.Text}` is declared twice in `{module}`",
                "Give each function of a module its own name.");
    }

    private static CkType Scalar(TypeResolver resolver, TypeRef written, string subject)
    {
        var type = resolver.ResolveStored(written);
        return type.IsScalar
            ? type
            : throw new DiagnosticException(written.File, written.Span,
                $"{subject} {type}, and a record or list parameter or result is not delivered yet",
                "Pass and return integers and Bool so far.");
    }
}
