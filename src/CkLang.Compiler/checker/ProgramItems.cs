using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The items a program may declare so far: a function with a body and no parameters, a constant and a record. Every
/// item parses in every file; the others only a stdlib unit declares yet, and a program that writes one is refused here.
/// </summary>
public static class ProgramItems
{
    private const string DeliveredHelp = "This compiler checks `fn`, `const` and `record` in a program so far.";

    public static void Require(IEnumerable<Item> items)
    {
        foreach (var item in items)
        {
            if (item is FnDecl fn)
            {
                RequireFn(fn);
            }
            else if (item is not (ConstDecl or RecordDecl))
            {
                var keyword = item.Tokens().First();
                throw new DiagnosticException(item.File, keyword.Span,
                    $"`{keyword.Text}` is not delivered in programs yet; only a stdlib unit declares it", DeliveredHelp);
            }
        }
    }

    private static void RequireFn(FnDecl fn)
    {
        var signature = fn.Signature;
        if ((signature.Generics?.Open ?? signature.Parameters.Parameters.FirstOrDefault()?.Name ?? signature.Where?.Keyword) is { } first)
        {
            throw new DiagnosticException(fn.File, first.Span,
                $"`{fn.Name.Text}` declares parameters, generics or a `where` clause, which are not delivered in programs yet",
                "Write a function that takes nothing, as in `fn main() -> Int { ... }`.");
        }

        if (fn.Body is null)
        {
            throw new DiagnosticException(fn.File, fn.Name.Span,
                $"`{fn.Name.Text}` has no body; a function without one is a Floor leaf, which only Floor.ckh declares",
                "Give it a body: a block, or `=` and an expression.");
        }
    }
}
