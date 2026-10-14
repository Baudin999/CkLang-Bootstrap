using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// A function passed by its name to a parameter of type `Fn`, as `isEven` in `count(isEven, xs)`: a call to the
/// parameter calls it. It reads no scope, so the function alone keys it.
/// </summary>
public sealed record PassedFunction(HirFn Function) : FnBinding(KeyOf(Function))
{
    private const string Prefix = "fn ";

    private static string KeyOf(HirFn function)
    {
        var file = function.Span.File;
        var (line, column) = file.Position(function.Name.Span.Start);
        return $"{Prefix}{file.Path}:{line}:{column}";
    }
}
