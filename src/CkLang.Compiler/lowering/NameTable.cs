using CkLang.Compiler.Checker;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// The one compile-time table of what every name means while a program lowers, keyed by its declaration and the depth
/// its function is open at: a slot, as `double_n`, the argument a substituted parameter reads, lowered anew at each
/// read, as `10` in `double(10)`, or what a parameter of type `Fn` binds. A function opens while its body lowers, as
/// the entry, a specialization, or a call lowered in place, and opens one deeper for a call to it that lowers while it
/// is open, as the inner `add` of `add(add(a, b), c)` does when the outer one reads its `x`. Without recursion nothing
/// else opens a function twice, so a declaration and its function's depth name one instance, and a name past the first
/// depth carries it, as `add_x#2`. Each opening is numbered per function, which tells a lambda's instances apart.
/// A generic function opens at the types its call pins, so a type parameter, `T`, names the type of its instance.
/// </summary>
public sealed class NameTable
{
    private const string Joiner = "_";
    private const string Deeper = "#";

    private readonly Dictionary<FnDecl, int> _depths = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<FnDecl, int> _openings = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<FnDecl, Dictionary<int, int>> _instances = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<Node, Dictionary<int, NameMeaning>> _meanings = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<FnDecl, IReadOnlyList<CkType?>> _types = new(ReferenceEqualityComparer.Instance);
    private readonly NodeTable<Node, FnDecl> _owners;
    private readonly Substitution _concrete;

    /// <summary>How many generic functions are open now; with none, every type is concrete as written.</summary>
    private int _generic;

    public NameTable(NodeTable<Node, FnDecl> owners)
    {
        _owners = owners;
        _concrete = new Substitution(_types);
    }

    /// <summary>
    /// <paramref name="lower"/> run with <paramref name="function"/> open one deeper, at <paramref name="types"/>, one
    /// concrete type per type parameter of a generic function.
    /// </summary>
    public T Open<T>(FnDecl function, IReadOnlyList<CkType> types, Func<T> lower)
    {
        var depth = _depths[function] = Depth(function) + 1;
        var opening = _openings[function] = _openings.GetValueOrDefault(function) + 1;
        ByDepth(_instances, function)[depth] = opening;
        var outer = _types.GetValueOrDefault(function);
        _types[function] = types;
        var generic = types.Count > 0 ? 1 : 0;
        _generic += generic;
        var value = lower();
        _generic -= generic;
        _depths[function] = depth - 1;
        _types[function] = outer ?? [];
        return value;
    }

    /// <summary><paramref name="type"/> with each type parameter in it the type of its function's instance open now.</summary>
    public CkType Concrete(CkType type) => _generic == 0 ? type : type.Accept(_concrete);

    /// <summary>`function_name`, the name of <paramref name="declaration"/>, with its function's depth past the first.</summary>
    public string Name(Node declaration, Token name)
    {
        var function = _owners.Of(declaration);
        var depth = Depth(function);
        return depth > 1 ? $"{function.Name.Text}{Joiner}{name.Text}{Deeper}{depth}" : $"{function.Name.Text}{Joiner}{name.Text}";
    }

    /// <summary>
    /// Which instance of its function <paramref name="lambda"/> is written in now: the depth, and the opening at that
    /// depth, which differ for each time the function's body lowers.
    /// </summary>
    public string Instance(LambdaExpression lambda)
    {
        var function = _owners.Of(lambda);
        var depth = Depth(function);
        return $"{depth}{Deeper}{_instances[function][depth]}";
    }

    /// <summary><paramref name="declaration"/> means the slot or place <paramref name="value"/>.</summary>
    public LoweredValue.Placed Bind(Node declaration, LoweredValue.Placed value)
    {
        Set(declaration, new NameMeaning(value, null, null));
        return value;
    }

    /// <summary><paramref name="parameter"/> of a substituted leaf reads <paramref name="argument"/>, lowered at each read.</summary>
    public void Substitute(Parameter parameter, Expression argument) => Set(parameter, new NameMeaning(null, argument, null));

    /// <summary><paramref name="parameter"/>, of type `Fn`, binds <paramref name="passed"/>.</summary>
    public void Pass(Parameter parameter, FnBinding passed) => Set(parameter, new NameMeaning(null, null, passed));

    /// <summary>What <paramref name="declaration"/> means in the instance of its function open now.</summary>
    public NameMeaning Of(Node declaration) => _meanings[declaration][Depth(_owners.Of(declaration))];

    private void Set(Node declaration, NameMeaning meaning) => ByDepth(_meanings, declaration)[Depth(_owners.Of(declaration))] = meaning;

    private int Depth(FnDecl function) => _depths.GetValueOrDefault(function);

    private static Dictionary<int, T> ByDepth<TKey, T>(Dictionary<TKey, Dictionary<int, T>> table, TKey key)
        where TKey : notnull =>
        table.TryGetValue(key, out var byDepth) ? byDepth : table[key] = [];
}
