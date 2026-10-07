using System.Collections.Immutable;
using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Where lowering stands among the calls it lowers in place: the inline or substituted instance whose slots it names,
/// as in `first#1.second#1.`, and the parameters of every substituted leaf it is inside, each bound to what it reads.
/// An argument lowers in the scope of its call, never in the leaf's.
/// </summary>
public sealed class CallScope
{
    private const string Instance = "#";
    private const string Joiner = ".";

    private readonly Dictionary<string, int> _instances = new(StringComparer.Ordinal);
    private ImmutableDictionary<Node, ParameterRead> _bound =
        ImmutableDictionary.Create<Node, ParameterRead>(ReferenceEqualityComparer.Instance);

    public string Prefix { get; private set; } = string.Empty;

    /// <summary>What every parameter of a substituted leaf reads here.</summary>
    public ImmutableDictionary<Node, ParameterRead> Reads => _bound;

    public string Next(string callee)
    {
        var name = $"{Prefix}{callee}";
        _instances[name] = _instances.GetValueOrDefault(name) + 1;
        return $"{name}{Instance}{_instances[name]}{Joiner}";
    }

    /// <summary>What a parameter of a substituted leaf reads here, or null for any other declaration.</summary>
    public ParameterRead? Read(Node declaration) => _bound.GetValueOrDefault(declaration);

    /// <summary>
    /// The read of a parameter whose <paramref name="argument"/> lowers as <paramref name="type"/> in the scope that
    /// stands now, or that reads <paramref name="slot"/> when its call bound it once.
    /// </summary>
    public ParameterRead Argument(Expression argument, CkType type, LoweredValue? slot) =>
        new(slot, argument, type, Prefix, _bound);

    /// <summary><paramref name="lower"/> run in the instance <paramref name="prefix"/>, with <paramref name="parameters"/> bound.</summary>
    public T Within<T>(string prefix, IEnumerable<KeyValuePair<Node, ParameterRead>> parameters, Func<T> lower) =>
        Within(prefix, _bound.SetItems(parameters), lower);

    /// <summary><paramref name="lower"/> run in the scope of the call <paramref name="read"/> came from.</summary>
    public T Within<T>(ParameterRead read, Func<T> lower) => Within(read.Prefix, read.Reads, lower);

    /// <summary><paramref name="lower"/> run in the instance <paramref name="prefix"/>, with only <paramref name="bound"/> bound.</summary>
    public T Within<T>(string prefix, ImmutableDictionary<Node, ParameterRead> bound, Func<T> lower)
    {
        var (outerPrefix, outerBound) = (Prefix, _bound);
        (Prefix, _bound) = (prefix, bound);
        var value = lower();
        (Prefix, _bound) = (outerPrefix, outerBound);
        return value;
    }
}
