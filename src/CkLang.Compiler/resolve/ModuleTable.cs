using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The modules of one side of a compile, the stdlib's or the project's, by their full names, each with its functions,
/// its constants and its types by name, and the namespaces they stand in. A path in a stdlib unit names a stdlib module,
/// and a path in a project file a project module.
/// <para>
/// A file's folders are its namespace, and its `mod` line names the module in it: `Game/Net/Bla.ck` with `mod Bla` is
/// `Game::Net::Bla`. A module named like its folder is that folder's own: `Game/Net/Socket/Socket.ck` with
/// `mod Socket` is `Game::Net::Socket`. A folder that is no module's own is a namespace alone. The stdlib stands in no
/// folder, so its modules are named by their `mod` lines.
/// </para>
/// </summary>
public sealed class ModuleTable
{
    private readonly Dictionary<string, Entry> _modules = new(StringComparer.Ordinal);

    /// <summary>Each folder that holds a file, at any depth, by its full name, `Game` or `Game::Net`, with its names.</summary>
    private readonly Dictionary<string, IReadOnlyList<string>> _folders = new(StringComparer.Ordinal);

    /// <summary>
    /// The modules and the namespaces directly in each namespace, by the full name of that namespace, the root's by the
    /// empty name: each by its own last name and its full name.
    /// </summary>
    private readonly Dictionary<string, List<(string Name, string Full)>> _inside = new(StringComparer.Ordinal);

    /// <summary>The full names of the modules whose files stand in each folder, by the folder's full name.</summary>
    private readonly Dictionary<string, List<string>> _standing = new(StringComparer.Ordinal);

    /// <summary>Each folder that is no module's own, the namespace alone, by its full name.</summary>
    private readonly Dictionary<string, NamespaceSymbol> _namespaces = new(StringComparer.Ordinal);

    /// <summary>
    /// The modules of <paramref name="files"/>, headers and `.ck` files, each written into the `mod` line of each of its
    /// files with <paramref name="phase"/>, and each of its functions and constants into the item. A function or
    /// a constant a module declares twice keeps its first in the table, and the second declares its own symbol, which no
    /// name reaches; Declarations refuses it. A header's function is the signature of the function of its name the
    /// module's `.ck` files declare, and declares that function's symbol: <see cref="Sign"/>. A module that stands
    /// beside a folder of its name is refused: <see cref="RequireApart"/>.
    /// </summary>
    public ModuleTable(IReadOnlyList<HirFile> files, HirPhase phase, Refusals refusals) => Add(files, phase, refusals);

    private ModuleTable()
    {
    }

    /// <summary>
    /// The modules of this table and of <paramref name="files"/>, as the constructor makes them, in a table of their
    /// own, so what it adds leaves this one as it is: the stdlib's units a project's compile builds over the stdlib's.
    /// </summary>
    public ModuleTable Extend(IReadOnlyList<HirFile> files, HirPhase phase, Refusals refusals)
    {
        var table = new ModuleTable();
        foreach (var (name, entry) in _modules)
        {
            table._modules.Add(name, entry);
        }

        foreach (var (name, folder) in _folders)
        {
            table._folders.Add(name, folder);
        }

        foreach (var (name, inside) in _inside)
        {
            table._inside.Add(name, [.. inside]);
        }

        foreach (var (name, standing) in _standing)
        {
            table._standing.Add(name, [.. standing]);
        }

        foreach (var (name, space) in _namespaces)
        {
            table._namespaces.Add(name, space);
        }

        table.Add(files, phase, refusals);
        return table;
    }

    private void Add(IReadOnlyList<HirFile> files, HirPhase phase, Refusals refusals)
    {
        var added = new List<Entry>();
        foreach (var named in files.GroupBy(file => Syntax.Path(Names(file)), StringComparer.Ordinal))
        {
            Place(Names(named.First()));
            Stand(Syntax.Path(named.First().Span.File.Folders), named.Key);
            var module = new ModuleSymbol(named.Key, [.. named]);
            var entry = new Entry(module);
            foreach (var file in named)
            {
                file.Module.Declares.Write(phase, module);
            }

            foreach (var fn in Items<HirFn>(named.Where(file => !file.Header)))
            {
                var symbol = new FunctionSymbol(fn);
                fn.Declares.Write(phase, symbol);
                entry.Functions.TryAdd(fn.Name.Text, symbol);
            }

            foreach (var signature in Items<HirFn>(named.Where(file => file.Header)))
            {
                Sign(entry, signature, phase, refusals);
            }

            foreach (var constant in Items<HirConst>(named))
            {
                Declare(entry, constant, phase);
            }

            _modules[named.Key] = entry;
            added.Add(entry);
        }

        foreach (var file in files)
        {
            Folders(file);
        }

        foreach (var entry in added)
        {
            RequireApart(entry.Module, refusals);
        }
    }

    /// <summary>
    /// The names of the module of <paramref name="file"/>, its full name: its folders, then the name its `mod` line
    /// writes, unless that name is its last folder's, whose own module it is.
    /// </summary>
    private static IReadOnlyList<string> Names(HirFile file)
    {
        var folders = file.Span.File.Folders;
        var name = file.Module.Name.Text;
        if (folders.Count > 0 && folders[^1] == name)
        {
            return folders;
        }

        return [.. folders, name];
    }

    /// <summary>Notes that the files of the module <paramref name="module"/> stand in the folder <paramref name="folder"/>.</summary>
    private void Stand(string folder, string module)
    {
        if (!_standing.TryGetValue(folder, out var standing))
        {
            standing = _standing[folder] = [];
        }

        standing.Add(module);
    }

    /// <summary>The full names of the modules whose files stand in the folder <paramref name="folder"/>, a full name.</summary>
    public IReadOnlyList<string> StandingIn(string folder) => _standing.GetValueOrDefault(folder) ?? [];

    /// <summary>Notes the module or the namespace of <paramref name="names"/> inside the namespace its names before the last name.</summary>
    private void Place(IReadOnlyList<string> names)
    {
        var outer = Syntax.Path([.. names.Take(names.Count - 1)]);
        if (!_inside.TryGetValue(outer, out var inside))
        {
            inside = _inside[outer] = [];
        }

        inside.Add((names[^1], Syntax.Path(names)));
    }

    /// <summary>
    /// Notes each folder <paramref name="file"/> stands in, from the outermost, and makes each that is no module's own a
    /// namespace, which the first file in it names.
    /// </summary>
    private void Folders(HirFile file)
    {
        var folders = file.Span.File.Folders;
        for (var depth = 1; depth <= folders.Count; depth++)
        {
            IReadOnlyList<string> names = [.. folders.Take(depth)];
            var folder = Syntax.Path(names);
            _folders.TryAdd(folder, names);
            if (!_modules.ContainsKey(folder) && !_namespaces.ContainsKey(folder))
            {
                _namespaces.Add(folder, new NamespaceSymbol(folder, file.Module));
                Place(names);
            }
        }
    }

    /// <summary>
    /// Refuses <paramref name="module"/> when it stands beside a folder of its name, as a root `Game.ck` beside the
    /// folder `Game`: its name would name both, and the folder's own module stands in the folder, as `Game/Game.ck`.
    /// </summary>
    private void RequireApart(ModuleSymbol module, Refusals refusals)
    {
        if (!_folders.ContainsKey(module.Name))
        {
            return;
        }

        foreach (var file in module.Files.Where(file => Syntax.Path(file.Span.File.Folders) != module.Name))
        {
            var name = file.Module.Name;
            refusals.Refuse(file.Module.Span, name, $"`mod {name.Text}` stands beside the folder `{name.Text}`, so `{module.Name}` would name both",
                $"Move it into the folder, as `{name.Text}/{name.Text}`, the folder's own module, or give the module or the folder another name.",
                ErrorCodes.ModuleBesideFolder);
        }
    }

    /// <summary>
    /// The module or the namespace of the full name <paramref name="name"/>, as `Game` or `Game::Net::Socket`, or null
    /// when no file stands in it.
    /// </summary>
    public Symbol? Node(string name)
    {
        if (_modules.TryGetValue(name, out var entry))
        {
            return entry.Module;
        }

        return _namespaces.GetValueOrDefault(name);
    }

    /// <summary>
    /// What <paramref name="name"/>, the first name of a path written in <paramref name="reader"/>, names: a neighbour,
    /// the module or the namespace of that name in the reader's folder, or the folder itself when it bears the name;
    /// else the module or the namespace of that name at the root. Null when it is none of these.
    /// </summary>
    public Symbol? First(HirFile reader, string name) => Neighbour(reader.Span.File.Folders, name) ?? Node(name);

    /// <summary>
    /// The neighbour <paramref name="name"/> names to code in <paramref name="folders"/>: the module or the namespace
    /// of that name in the folder, or the folder itself when it bears the name; null at the root, whose names the whole
    /// program reaches, and when it names none.
    /// </summary>
    public Symbol? Neighbour(IReadOnlyList<string> folders, string name)
    {
        if (folders.Count == 0)
        {
            return null;
        }

        if (folders[^1] == name)
        {
            return Node(Syntax.Path(folders));
        }

        return Node(Syntax.Path([.. folders, name]));
    }

    /// <summary>
    /// The modules and the namespaces <paramref name="names"/>, written in <paramref name="reader"/>, reach one after
    /// another, as `Game`, `Game::Net` and `Game::Net::Socket` of `Game::Net::Socket`: the first as <see cref="First"/>
    /// finds it, then each one the one before holds. It stops before the first name that reaches none, so it is empty
    /// when the first does not.
    /// </summary>
    public IReadOnlyList<Symbol> Reach(HirFile reader, IReadOnlyList<string> names)
    {
        var nodes = new List<Symbol>();
        var node = First(reader, names[0]);
        while (node is not null)
        {
            nodes.Add(node);
            if (nodes.Count == names.Count)
            {
                break;
            }

            node = Node(Syntax.Path(Name(node), names[nodes.Count]));
        }

        return nodes;
    }

    /// <summary>The full name of <paramref name="node"/>, a module or a namespace.</summary>
    public static string Name(Symbol node) => node switch
    {
        ModuleSymbol module => module.Name,
        NamespaceSymbol space => space.Name,
        _ => throw new InvalidOperationException($"compiler bug: a {node.GetType().Name} is no module and no namespace"),
    };

    /// <summary>
    /// Each name code in the folder <paramref name="folder"/>, a full name, reaches a module or a namespace by, as
    /// <see cref="First"/> finds it there, with what it reaches: the folder itself by its last name, unless it stands at
    /// the root, where the whole program reaches it by that name, and each module and namespace directly in it.
    /// </summary>
    public IEnumerable<(string Name, Symbol Node)> Neighbours(string folder)
    {
        var names = _folders[folder];
        if (names.Count > 1)
        {
            yield return (names[^1], Node(folder)!);
        }

        foreach (var (name, full) in Inside(folder))
        {
            yield return (name, Node(full)!);
        }
    }

    /// <summary>The modules and the namespaces directly in the namespace <paramref name="outer"/>, the root's by the empty name, in the order of their names.</summary>
    private IEnumerable<(string Name, string Full)> Inside(string outer) =>
        (_inside.GetValueOrDefault(outer) ?? []).OrderBy(inside => inside.Name, StringComparer.Ordinal);

    /// <summary>Every folder a file stands in, by its full name.</summary>
    public IEnumerable<string> FolderNames => _folders.Keys;

    /// <summary>
    /// Every module and namespace that stands at the root, which the whole program reaches by its name, as `Main` or
    /// `Game` of `Game/Net/Bla.ck`; every module of the stdlib.
    /// </summary>
    public IEnumerable<Symbol> Roots => Inside(string.Empty).Select(root => Node(root.Full)!);

    /// <summary>Each item of kind <typeparamref name="T"/> that <paramref name="files"/> hold.</summary>
    private static IEnumerable<T> Items<T>(IEnumerable<HirFile> files) => files.SelectMany(file => file.Items).OfType<T>();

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
            $"Write `fn {name}` with its body in a `.ck` file of `{entry.Module.Name}`, or take its signature out of the header.",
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
