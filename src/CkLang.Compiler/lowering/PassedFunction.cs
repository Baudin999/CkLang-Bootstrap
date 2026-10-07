using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// A function passed by its name to a parameter of type `Fn`, as `isEven` in `count(isEven, xs)`: a call to the
/// parameter calls it. It reads no scope, so the function alone keys it.
/// </summary>
public sealed record PassedFunction(FnDecl Function) : FnBinding(KeyOf(Function))
{
    private const string Prefix = "fn ";

    private static string KeyOf(FnDecl function)
    {
        var (line, column) = function.File.Position(function.Name.Span.Start);
        return $"{Prefix}{function.File.Path}:{line}:{column}";
    }
}
