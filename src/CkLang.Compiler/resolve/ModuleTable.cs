using CkLang.Compiler.Foundation;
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
    /// The modules of <paramref name="headers"/> and <paramref name="sources"/>, each written into the `mod` line of each
    /// of its files with <paramref name="phase"/>, and each of its functions and constants into the item. A function or
    /// a constant a module declares twice keeps its first in the table, and the second declares its own symbol, which no
    /// name reaches; Declarations refuses it. A header's function is the signature of the function of its name the
    /// module's `.ck` files declare, and declares that function's symbol: <see cref="Sign"/>.
    /// </summary>
    public ModuleTable(IReadOnlyList<HirFile> headers, IReadOnlyList<HirFile> sources, HirPhase phase, Refusals refusals)
    {
        foreach (var named in headers.Concat(sources).GroupBy(file => file.Module.Name.Text, StringComparer.Ordinal))
        {
            var module = new ModuleSymbol(named.Key, [.. named]);
            var entry = new Entry(module);
            foreach (var file in named)
            {
                file.Module.Declares.Write(phase, module);
            }

            foreach (var fn in Items<HirFn>(sources, named.Key))
            {
                var symbol = new FunctionSymbol(fn);
                fn.Declares.Write(phase, symbol);
                entry.Functions.TryAdd(fn.Name.Text, symbol);
            }

            foreach (var signature in Items<HirFn>(headers, named.Key))
            {
                Sign(entry, signature, phase, refusals);
            }

            foreach (var constant in Items<HirConst>(named, named.Key))
            {
                Declare(entry, constant, phase);
            }

            _modules[named.Key] = entry;
        }
    }

    /// <summary>Each item of kind <typeparamref name="T"/> that the files of <paramref name="files"/> of the module <paramref name="module"/> hold.</summary>
    private static IEnumerable<T> Items<T>(IEnumerable<HirFile> files, string module) =>
        files.Where(file => file.Module.Name.Text == module).SelectMany(file => file.Items).OfType<T>();

    /// <summary>Every module of this side.</summary>
    public IEnumerable<ModuleSymbol> Modules => _modules.Values.Select(entry => entry.Module);

    public ModuleSymbol? Module(string name) => _modules.TryGetValue(name, out var entry) ? entry.Module : null;

    /// <summary>
    /// The function <paramref name="name"/> the module <paramref name="module"/> declares, the refusal of a header's
    /// signature of that name that no body answers, or null.
    /// </summary>
    public Symbol? Function(string module, string name) =>
        _modules.TryGetValue(module, out var entry) ? entry.Functions.GetValueOrDefault(name) : null;

    /// <summary>The constant <paramref name="name"/> the module <paramref name="module"/> declares, or null.</summary>
    public ConstSymbol? Constant(string module, string name) =>
        _modules.TryGetValue(module, out var entry) ? entry.Constants.GetValueOrDefault(name) : null;

    /// <summary>Notes that <paramref name="module"/> declares <paramref name="type"/> by <paramref name="name"/>.</summary>
    public void AddType(string module, string name, Symbol type)
    {
        var entry = _modules[module];
        if (!entry.Types.TryGetValue(name, out var named))
        {
            named = entry.Types[name] = [];
        }

        named.Add(type);
    }

    /// <summary>Every type <paramref name="name"/> that the module <paramref name="module"/> declares.</summary>
    public IReadOnlyList<Symbol> Types(string module, string name) =>
        _modules.TryGetValue(module, out var entry) ? entry.Types.GetValueOrDefault(name) ?? [] : [];

    /// <summary>
    /// The functions of <paramref name="module"/>, the outermost scope of each of its files, by name: each its symbol,
    /// or the refusal of a header's signature that no body answers.
    /// </summary>
    public IEnumerable<KeyValuePair<string, Symbol>> Functions(string module) => _modules[module].Functions;

    /// <summary>The constants of <paramref name="module"/>, which share that outermost scope with its functions.</summary>
    public IEnumerable<ConstSymbol> Constants(string module) => _modules[module].Constants.Values;

    /// <summary>
    /// Makes <paramref name="signature"/>, a function a header of the module of <paramref name="entry"/> declares by its
    /// signature, declare the function of its name a `.ck` file of the module gives a body. A second signature of a name
    /// is refused as a name declared twice, and a signature no body answers is refused, its refusal what its name reads
    /// in the module and through its path; each declares its own symbol, which no name reaches.
    /// </summary>
    private static void Sign(Entry entry, HirFn signature, HirPhase phase, Refusals refusals)
    {
        var name = signature.Name.Text;
        if (entry.Signed.Contains(name))
        {
            signature.Declares.Write(phase, new FunctionSymbol(signature));
            refusals.Refuse(signature.Span, signature.Name, $"the headers of `{entry.Module.Name}` declare the function `{name}` twice",
                "Declare each function's signature once.", ErrorCodes.Duplicate);
            return;
        }

        entry.Signed.Add(name);
        if (entry.Functions.GetValueOrDefault(name) is FunctionSymbol answered)
        {
            signature.Declares.Write(phase, answered);
            return;
        }

        signature.Declares.Write(phase, new FunctionSymbol(signature));
        entry.Functions[name] = refusals.Refuse(signature.Span, signature.Name,
            $"the header of `{entry.Module.Name}` declares `fn {name}`, but no `.ck` file of `{entry.Module.Name}` gives it a body",
            $"Write `fn {name}` with its body in a `.ck` file of `mod {entry.Module.Name}`, or take its signature out of the header.",
            ErrorCodes.HeaderWithoutBody);
    }

    /// <summary>
    /// Declares <paramref name="constant"/>, a constant of the module of <paramref name="entry"/>. A function or a
    /// constant of its name before it keeps the name, and it declares its own symbol, which no name reaches; Declarations
    /// refuses it.
    /// </summary>
    private static void Declare(Entry entry, HirConst constant, HirPhase phase)
    {
        var symbol = new ConstSymbol(constant);
        constant.Declares.Write(phase, symbol);
        var name = constant.Name.Text;
        if (entry.Functions.ContainsKey(name))
        {
            return;
        }

        entry.Constants.TryAdd(name, symbol);
    }

    /// <summary>
    /// What one module declares: itself, its functions, constants and types by name, and the names of the functions a
    /// header declares by its signature.
    /// </summary>
    private sealed class Entry(ModuleSymbol module)
    {
        public ModuleSymbol Module { get; } = module;

        public Dictionary<string, Symbol> Functions { get; } = new(StringComparer.Ordinal);

        public Dictionary<string, ConstSymbol> Constants { get; } = new(StringComparer.Ordinal);

        public Dictionary<string, List<Symbol>> Types { get; } = new(StringComparer.Ordinal);

        public HashSet<string> Signed { get; } = new(StringComparer.Ordinal);
    }
}
