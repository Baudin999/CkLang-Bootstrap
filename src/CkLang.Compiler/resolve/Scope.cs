using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// One scope of names, inside the scope it is opened in, which a lookup reaches when this one does not bind the name:
/// the innermost binding of a name is the one it refers to. A value is a function of the module, a parameter, a `let`,
/// a loop variable, a pattern's binding or an operator's witness; a type is a type parameter. A scope binds a name
/// that no scope it is opened in binds, which ResolverState.Bind refuses; a name bound twice answers the later one, so
/// the reads of a refused name do not refuse again.
/// </summary>
public sealed class Scope
{
    private readonly Scope? _outer;
    private readonly Dictionary<string, Symbol> _values = new(StringComparer.Ordinal);
    private readonly Dictionary<string, TypeParameterSymbol> _types = new(StringComparer.Ordinal);

    private Scope(Scope? outer, HirSide side, IReadOnlyList<string> folders)
    {
        _outer = outer;
        Side = side;
        Folders = folders;
    }

    /// <summary>The side of the compile whose code this scope reads: a stdlib unit sees the stdlib's names alone, a project file both.</summary>
    public HirSide Side { get; }

    /// <summary>The folders the code this scope reads stands in, whose neighbours it reaches by their short names.</summary>
    public IReadOnlyList<string> Folders { get; }

    /// <summary>A new outermost scope for the code of <paramref name="file"/>, which binds nothing yet.</summary>
    public static Scope Root(HirFile file) => new(null, file.Side, file.Span.File.Folders);

    /// <summary>A scope opened inside this one.</summary>
    public Scope Inner() => new(this, Side, Folders);

    /// <summary>Binds <paramref name="name"/> to <paramref name="symbol"/>: a type parameter as a type, any other symbol as a value.</summary>
    public void Bind(string name, Symbol symbol)
    {
        if (symbol is TypeParameterSymbol parameter)
        {
            _types[name] = parameter;
        }
        else
        {
            _values[name] = symbol;
        }
    }

    public Symbol? Value(string name) => _values.GetValueOrDefault(name) ?? _outer?.Value(name);

    public TypeParameterSymbol? Type(string name) => _types.GetValueOrDefault(name) ?? _outer?.Type(name);

    /// <summary>The scope that binds the value <paramref name="name"/> refers to here: this one or one it is opened in; null when none does.</summary>
    public Scope? Binder(string name) => _values.ContainsKey(name) ? this : _outer?.Binder(name);

    /// <summary>Whether this scope is <paramref name="outer"/> or opened inside it, however deep.</summary>
    public bool Within(Scope outer) => this == outer || (_outer?.Within(outer) ?? false);
}
