using System.Collections.Immutable;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Where lowering stands among the calls it lowers in place: the inline or substituted instance whose slots it names,
/// as in `first#1.second#1.`, and the parameters of every substituted leaf it is inside, each bound to how its argument
/// lowers. An argument lowers in the scope of its call, never in the leaf's.
/// </summary>
public sealed class CallScope
{
    private const string Instance = "#";
    private const string Joiner = ".";

    private readonly Dictionary<string, int> _instances = new(StringComparer.Ordinal);
    private ImmutableDictionary<Node, Func<LoweredValue>> _bound =
        ImmutableDictionary.Create<Node, Func<LoweredValue>>(ReferenceEqualityComparer.Instance);

    /// <summary>What every slot named here starts with: empty in a function's own body.</summary>
    public string Prefix { get; private set; } = string.Empty;

    /// <summary>The prefix of the next instance of <paramref name="callee"/> here, numbered from 1.</summary>
    public string Next(string callee)
    {
        var name = $"{Prefix}{callee}";
        _instances[name] = _instances.GetValueOrDefault(name) + 1;
        return $"{name}{Instance}{_instances[name]}{Joiner}";
    }

    /// <summary>The value a parameter of a substituted leaf reads here, or null for any other declaration.</summary>
    public LoweredValue? Read(Node declaration) => _bound.TryGetValue(declaration, out var read) ? read() : null;

    /// <summary><paramref name="lower"/>, to run later in the scope that stands now.</summary>
    public Func<LoweredValue> Later(Func<LoweredValue> lower)
    {
        var (prefix, bound) = (Prefix, _bound);
        return () => Within(prefix, bound, lower);
    }

    /// <summary><paramref name="lower"/> run in the instance <paramref name="prefix"/>, with <paramref name="parameters"/> bound.</summary>
    public T Within<T>(string prefix, IEnumerable<KeyValuePair<Node, Func<LoweredValue>>> parameters, Func<T> lower) =>
        Within(prefix, _bound.SetItems(parameters), lower);

    private T Within<T>(string prefix, ImmutableDictionary<Node, Func<LoweredValue>> bound, Func<T> lower)
    {
        var (outerPrefix, outerBound) = (Prefix, _bound);
        (Prefix, _bound) = (prefix, bound);
        var value = lower();
        (Prefix, _bound) = (outerPrefix, outerBound);
        return value;
    }
}
