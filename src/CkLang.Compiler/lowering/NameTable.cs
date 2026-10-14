using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// The one compile-time table of what every name means while a program lowers, keyed by its declaration and the depth
/// its function is open at: a slot, as `double_n`, the argument a substituted parameter reads, lowered anew at each
/// read, as `10` in `double(10)`, or what a parameter of type `Fn` binds. A function opens while its body lowers, as
/// the entry, a specialization, or a call lowered in place, and opens one deeper for a call to it that lowers while it
/// is open, as the inner `add` of `add(add(a, b), c)` does when the outer one reads its `x`. Without recursion nothing
/// else opens a function twice, so a declaration and its function's depth name one instance, and a name past the first
/// depth carries it, as `add_x#2`. Each opening is numbered per function, which tells a lambda's instances apart.
/// A generic function opens at the types its call pins, so a type parameter, `T`, names the type of its instance. The
/// function a declaration is written in is the owner the resolver wrote for it.
/// </summary>
public sealed class NameTable
{
    private const string Joiner = "_";
    private const string Deeper = "#";

    private readonly Dictionary<HirFn, int> _depths = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirFn, int> _openings = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirFn, Dictionary<int, int>> _instances = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirNode, Dictionary<int, NameMeaning>> _meanings = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirNode, IReadOnlyList<CkType?>> _types = new(ReferenceEqualityComparer.Instance);
    private readonly Substitution _concrete;

    /// <summary>How many generic functions are open now; with none, every type is concrete as written.</summary>
    private int _generic;

    public NameTable() => _concrete = new Substitution(_types);

    /// <summary>
    /// <paramref name="lower"/> run with <paramref name="function"/> open one deeper, at <paramref name="types"/>, one
    /// concrete type per type parameter of a generic function, its impl's first, which the impl's type parameters read too.
    /// </summary>
    public T Open<T>(HirFn function, IReadOnlyList<CkType> types, Func<T> lower)
    {
        var depth = _depths[function] = Depth(function) + 1;
        var opening = _openings[function] = _openings.GetValueOrDefault(function) + 1;
        ByDepth(_instances, function)[depth] = opening;
        var owners = function.TypeOwners;
        var outer = owners.Select(owner => _types.GetValueOrDefault(owner)).ToList();
        foreach (var owner in owners)
        {
            _types[owner] = types;
        }

        var generic = types.Count > 0 ? 1 : 0;
        _generic += generic;
        var value = lower();
        _generic -= generic;
        _depths[function] = depth - 1;
        foreach (var (owner, held) in owners.Zip(outer))
        {
            _types[owner] = held ?? [];
        }

        return value;
    }

    /// <summary><paramref name="type"/> with each type parameter in it the type of its function's instance open now.</summary>
    public CkType Concrete(CkType type) => _generic == 0 ? type : type.Accept(_concrete);

    /// <summary>`function_name`, the name of <paramref name="declaration"/>, with its function's depth past the first.</summary>
    public string Name(HirNode declaration, Token name)
    {
        var function = Owner(declaration);
        var depth = Depth(function);
        return depth > 1 ? $"{function.Name.Text}{Joiner}{name.Text}{Deeper}{depth}" : $"{function.Name.Text}{Joiner}{name.Text}";
    }

    /// <summary>
    /// Which instance of its function <paramref name="lambda"/> is written in now: the depth, and the opening at that
    /// depth, which differ for each time the function's body lowers.
    /// </summary>
    public string Instance(HirLambda lambda)
    {
        var function = Owner(lambda);
        var depth = Depth(function);
        return $"{depth}{Deeper}{_instances[function][depth]}";
    }

    /// <summary><paramref name="declaration"/> means the slot or place <paramref name="value"/>.</summary>
    public LoweredValue.Placed Bind(HirNode declaration, LoweredValue.Placed value)
    {
        Set(declaration, new NameMeaning(value, null, null));
        return value;
    }

    /// <summary><paramref name="parameter"/> of a substituted leaf reads <paramref name="argument"/>, lowered at each read.</summary>
    public void Substitute(HirValueParameter parameter, HirExpression argument) => Set(parameter, new NameMeaning(null, argument, null));

    /// <summary><paramref name="parameter"/>, of type `Fn`, binds <paramref name="passed"/>.</summary>
    public void Pass(HirValueParameter parameter, FnBinding passed) => Set(parameter, new NameMeaning(null, null, passed));

    /// <summary>What <paramref name="declaration"/> means in the instance of its function open now.</summary>
    public NameMeaning Of(HirNode declaration) => _meanings[declaration][Depth(Owner(declaration))];

    private void Set(HirNode declaration, NameMeaning meaning) => ByDepth(_meanings, declaration)[Depth(Owner(declaration))] = meaning;

    private int Depth(HirFn function) => _depths.GetValueOrDefault(function);

    /// <summary>The function <paramref name="declaration"/>, a local or a lambda, is written in, which the resolver wrote as its owner.</summary>
    private static HirFn Owner(HirNode declaration)
    {
        var owner = declaration is HirValueParameter parameter ? parameter.Owner.Value
            : declaration is HirLambdaParameter lambdaParameter ? lambdaParameter.Owner.Value
            : declaration is HirBinding binding ? binding.Owner.Value
            : declaration is HirLoopVariable variable ? variable.Owner.Value
            : declaration is HirPatternValue value ? value.Owner.Value
            : declaration is HirBindingPattern typed ? typed.Owner.Value
            : declaration is HirDiscardPattern discard ? discard.Owner.Value
            : declaration is HirLambda lambda ? lambda.Owner.Value
            : throw new InvalidOperationException($"`{declaration}` is no local and no lambda, so no function owns it");
        return owner is FunctionSymbol function ? function.Function
            : owner is ImplMethodSymbol method ? method.Method
            : throw new InvalidOperationException($"`{declaration}` is owned by `{owner}`, which lowers no body");
    }

    private static Dictionary<int, T> ByDepth<TKey, T>(Dictionary<TKey, Dictionary<int, T>> table, TKey key)
        where TKey : notnull =>
        table.TryGetValue(key, out var byDepth) ? byDepth : table[key] = [];
}
