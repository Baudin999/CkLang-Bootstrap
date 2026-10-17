using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The assembly symbol of a function: `ck_Module.name` for a function of a project module, `ck_Module.implK.name` for
/// a method of the module's impl K, and the same under `ck.` for a unit of the stdlib. Instance N of a function with
/// type parameters or a parameter of type `Fn` ends in `.N`, and instance N of a lambda its function holds in
/// `.lambdaN`. No identifier holds a `.` or starts with a digit, so no two instances share a symbol.
/// </summary>
public static class FunctionSymbols
{
    private const string ProjectPrefix = "ck_";
    private const string StdlibPrefix = "ck.";
    private const string ImplPart = "impl";
    private const string Part = ".";
    private const string LambdaPart = "lambda";

    public static string Of(MirFunctionName name)
    {
        var module = $"{(name.InStdlib ? StdlibPrefix : ProjectPrefix)}{name.Module}";
        var declared = name.Impl is { } impl ? $"{module}{Part}{ImplPart}{impl}{Part}{name.Name}" : $"{module}{Part}{name.Name}";
        return name.Lambda is { } lambda ? $"{declared}{Part}{LambdaPart}{lambda}"
            : name.Instance is { } instance ? $"{declared}{Part}{instance}"
            : declared;
    }
}
