using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The assembly symbol of a function: `ck_Module.name` for a function of a project module, `ck_Module.implK.name` for
/// a method of the module's impl K, and the same under `ck.` for a unit of the stdlib. Instance N of a function with
/// type parameters ends in `.N`. No identifier holds a `.` or starts with a digit, so no two instances share a symbol.
/// </summary>
public static class FunctionSymbols
{
    private const string ProjectPrefix = "ck_";
    private const string StdlibPrefix = "ck.";
    private const string ImplPart = "impl";
    private const string Part = ".";

    public static string Of(MirFunctionName name)
    {
        var module = $"{(name.InStdlib ? StdlibPrefix : ProjectPrefix)}{name.Module}";
        var declared = name.Impl is { } impl ? $"{module}{Part}{ImplPart}{impl}{Part}{name.Name}" : $"{module}{Part}{name.Name}";
        return name.Instance is { } instance ? $"{declared}{Part}{instance}" : declared;
    }
}
