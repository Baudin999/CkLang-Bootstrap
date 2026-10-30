using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The assembly symbol of a function: `ck_Module.name` for a function of a project module, `ck_Module.implK.name` for
/// a method of the module's impl K, and the same under `ck.` for a unit of the stdlib, followed by what makes it this
/// instance as <see cref="MirFunctionName.Spelled"/> spells it, each function passed to it by its own symbol:
/// `ck_Main.keep&lt;Point&gt;`, `ck_Main.count&lt;ck_Main.isOdd&gt;`, `ck_Main.main.lambda1`. Two instances differ in
/// a type or a function passed, so no two share a symbol.
/// </summary>
public static class FunctionSymbols
{
    private const string ProjectPrefix = "ck_";
    private const string StdlibPrefix = "ck.";
    private const string ImplPart = "impl";
    private const string Part = ".";

    public static string Of(MirFunctionName name) => name.Spelled(Declared);

    private static string Declared(MirFunctionName name)
    {
        var module = $"{(name.InStdlib ? StdlibPrefix : ProjectPrefix)}{name.Module}";
        return name.Impl is { } impl ? $"{module}{Part}{ImplPart}{impl}{Part}{name.Name}" : $"{module}{Part}{name.Name}";
    }
}
