using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The modules of one side of a compile, the stdlib's or the project's, by name, each with its functions, its constants
/// and its types by name. A path in a stdlib unit names a stdlib module, and a path in a project file a project module.
/// </summary>
public sealed class ModuleTable
{
    private readonly Dictionary<string, Entry> _modules = new(StringComparer.Ordinal);

    /// <summary>
    /// The modules of <paramref name="files"/>, each written into the `mod` line of each of its files with
    /// <paramref name="phase"/>, and each of its functions and constants into the item. A function or a constant a
    /// module declares twice keeps its first in the table, and the second declares its own symbol, which no name reaches;
    /// Declarations refuses it.
    /// </summary>
    public ModuleTable(IReadOnlyList<HirFile> files, HirPhase phase)
    {
        foreach (var named in files.GroupBy(file => file.Module.Name.Text, StringComparer.Ordinal))
        {
            var module = new ModuleSymbol(named.Key, [.. named]);
            var entry = new Entry(module);
            foreach (var file in named)
            {
                file.Module.Declares.Write(phase, module);
            }

            foreach (var fn in named.SelectMany(file => file.Items).OfType<HirFn>())
            {
                var symbol = new FunctionSymbol(fn);
                fn.Declares.Write(phase, symbol);
                entry.Functions.TryAdd(fn.Name.Text, symbol);
            }

            foreach (var constant in named.SelectMany(file => file.Items).OfType<HirConst>())
            {
                var symbol = new ConstSymbol(constant);
                constant.Declares.Write(phase, symbol);
                if (!entry.Functions.ContainsKey(constant.Name.Text))
                {
                    entry.Constants.TryAdd(constant.Name.Text, symbol);
                }
            }

            _modules[named.Key] = entry;
        }
    }

    /// <summary>Every module of this side.</summary>
    public IEnumerable<ModuleSymbol> Modules => _modules.Values.Select(entry => entry.Module);

    public ModuleSymbol? Module(string name) => _modules.TryGetValue(name, out var entry) ? entry.Module : null;

    /// <summary>The function <paramref name="name"/> the module <paramref name="module"/> declares, or null.</summary>
    public FunctionSymbol? Function(string module, string name) =>
        _modules.TryGetValue(module, out var entry) ? entry.Functions.GetValueOrDefault(name) : null;

    /// <summary>The constant <paramref name="name"/> the module <paramref name="module"/> declares, or null.</summary>
    public ConstSymbol? Constant(string module, string name) =>
        _modules.TryGetValue(module, out var entry) ? entry.Constants.GetValueOrDefault(name) : null;

    /// <summary>Notes that <paramref name="module"/> declares <paramref name="type"/> by <paramref name="name"/>.</summary>
    public void AddType(string module, string name, Symbol type)
    {
        var types = _modules[module].Types;
        if (!types.TryGetValue(name, out var named))
        {
            named = types[name] = [];
        }

        named.Add(type);
    }

    /// <summary>Every type <paramref name="name"/> that the module <paramref name="module"/> declares.</summary>
    public IReadOnlyList<Symbol> Types(string module, string name) =>
        _modules.TryGetValue(module, out var entry) ? entry.Types.GetValueOrDefault(name) ?? [] : [];

    /// <summary>The functions of <paramref name="module"/>, the outermost scope of each of its files.</summary>
    public IEnumerable<FunctionSymbol> Functions(string module) => _modules[module].Functions.Values;

    /// <summary>The constants of <paramref name="module"/>, which share that outermost scope with its functions.</summary>
    public IEnumerable<ConstSymbol> Constants(string module) => _modules[module].Constants.Values;

    /// <summary>What one module declares: itself, and its functions, constants and types by name.</summary>
    private sealed class Entry(ModuleSymbol module)
    {
        public ModuleSymbol Module { get; } = module;

        public Dictionary<string, FunctionSymbol> Functions { get; } = new(StringComparer.Ordinal);

        public Dictionary<string, ConstSymbol> Constants { get; } = new(StringComparer.Ordinal);

        public Dictionary<string, List<Symbol>> Types { get; } = new(StringComparer.Ordinal);
    }
}
