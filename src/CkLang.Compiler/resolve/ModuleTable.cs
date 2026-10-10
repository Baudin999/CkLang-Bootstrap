using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The modules of one side of a compile, the stdlib's or the project's, by name, each with its functions by name. A
/// path in a stdlib unit names a stdlib module, and a path in a project file a project module.
/// </summary>
public sealed class ModuleTable
{
    private readonly Dictionary<string, (ModuleSymbol Module, Dictionary<string, FunctionSymbol> Functions)> _modules =
        new(StringComparer.Ordinal);

    /// <summary>
    /// The modules of <paramref name="files"/>. Where <paramref name="refusals"/> is given, a function a module
    /// declares twice is refused at its second name; the first one stays.
    /// </summary>
    public ModuleTable(IReadOnlyList<HirFile> files, Refusals? refusals)
    {
        foreach (var named in files.GroupBy(file => file.Module.Name.Text, StringComparer.Ordinal))
        {
            var module = new ModuleSymbol(named.Key, [.. named]);
            var functions = new Dictionary<string, FunctionSymbol>(StringComparer.Ordinal);
            foreach (var fn in named.SelectMany(file => file.Items).OfType<HirFn>())
            {
                if (!functions.TryAdd(fn.Name.Text, new FunctionSymbol(fn)))
                {
                    refusals?.Refuse(fn.Span, fn.Name, $"the function `{fn.Name.Text}` is declared twice in `{named.Key}`",
                        "Give each function of a module its own name.");
                }
            }

            _modules[named.Key] = (module, functions);
        }
    }

    public ModuleSymbol? Module(string name) => _modules.TryGetValue(name, out var entry) ? entry.Module : null;

    /// <summary>The function <paramref name="name"/> the module <paramref name="module"/> declares, or null.</summary>
    public FunctionSymbol? Function(string module, string name) =>
        _modules.TryGetValue(module, out var entry) ? entry.Functions.GetValueOrDefault(name) : null;

    /// <summary>The functions of <paramref name="module"/>, the outermost scope of each of its files.</summary>
    public IEnumerable<FunctionSymbol> Functions(string module) => _modules[module].Functions.Values;
}
