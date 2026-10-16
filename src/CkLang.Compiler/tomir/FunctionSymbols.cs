using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The assembly symbol of every function of a program, one per declaration: `ck_Module.name` for a function of a
/// project module, `ck_Module.implK.name` for a method of the module's impl K, counted from 0 in source order across
/// its files, and the same under `ck.` for a unit of the stdlib. No identifier holds a `.`, so no two declarations
/// share a symbol.
/// </summary>
public sealed class FunctionSymbols
{
    private const string ProjectPrefix = "ck_";
    private const string StdlibPrefix = "ck.";
    private const string ImplPart = "impl";
    private const string Part = ".";

    private readonly Dictionary<HirFn, string> _symbols = new(ReferenceEqualityComparer.Instance);

    public FunctionSymbols(HirProgram program)
    {
        Name(program.Stdlib, StdlibPrefix);
        Name(program.Files, ProjectPrefix);
    }

    public string Of(HirFn function) => _symbols[function];

    private void Name(IReadOnlyList<HirFile> files, string prefix)
    {
        var impls = new Dictionary<string, int>();
        foreach (var file in files)
        {
            var module = $"{prefix}{file.Module.Name.Text}";
            foreach (var item in file.Items)
            {
                if (item is HirFn function)
                {
                    _symbols[function] = $"{module}{Part}{function.Name.Text}";
                }
                else if (item is HirImpl impl)
                {
                    var index = impls.GetValueOrDefault(module);
                    impls[module] = index + 1;
                    foreach (var method in impl.Methods)
                    {
                        _symbols[method] = $"{module}{Part}{ImplPart}{index}{Part}{method.Name.Text}";
                    }
                }
            }
        }
    }
}
