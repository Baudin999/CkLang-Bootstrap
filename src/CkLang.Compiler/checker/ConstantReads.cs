using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the constants read of one another, in their values and in the sizes of their types. A value is known at compile
/// time, so a constant cannot read itself, directly or through the constants it reads: such a constant has no value.
/// One walk of the reads, by strongly connected components, orders the constants, each after the ones it reads, so the
/// type of each read is settled when it is read, and finds each constant that lies on a cycle.
/// </summary>
public sealed class ConstantReads
{
    private readonly Dictionary<HirConst, int> _index = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirConst, int> _low = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirConst, int> _component = new(ReferenceEqualityComparer.Instance);
    private readonly Stack<HirConst> _open = new();
    private readonly List<HirConst> _ordered = [];
    private int _components;

    /// <summary>Walks the reads of <paramref name="constants"/>, and of every constant their values read.</summary>
    public ConstantReads(IEnumerable<HirConst> constants)
    {
        foreach (var constant in constants)
        {
            if (!_index.ContainsKey(constant))
            {
                Visit(constant);
            }
        }
    }

    /// <summary>Every constant walked, each after the constants it reads; those on one cycle stay together.</summary>
    public IReadOnlyList<HirConst> Ordered => _ordered;

    /// <summary>Refuses <paramref name="constant"/> at the first read in it of a constant on its cycle, itself included.</summary>
    public void Require(HirConst constant, ErrorSink sink)
    {
        foreach (var (node, read) in Reads(constant))
        {
            if (_component[read] != _component[constant])
            {
                continue;
            }

            throw Refuse.At(sink, node.Span, $"the constant `{constant.Name.Text}` reads itself, so it has no value",
                "Give the constant a value that does not depend on itself.", ErrorCodes.ConstantCycle);
        }
    }

    private void Visit(HirConst constant)
    {
        var index = _index.Count;
        _index[constant] = index;
        _low[constant] = index;
        _open.Push(constant);
        foreach (var (_, read) in Reads(constant))
        {
            if (!_index.ContainsKey(read))
            {
                Visit(read);
                _low[constant] = Math.Min(_low[constant], _low[read]);
            }
            else if (!_component.ContainsKey(read))
            {
                _low[constant] = Math.Min(_low[constant], _index[read]);
            }
        }

        if (_low[constant] != index)
        {
            return;
        }

        HirConst member;
        do
        {
            member = _open.Pop();
            _component[member] = _components;
            _ordered.Add(member);
        }
        while (member != constant);
        _components++;
    }

    /// <summary>Each constant <paramref name="constant"/> reads, in the sizes of its type and in its value.</summary>
    public static IEnumerable<HirConst> Of(HirConst constant) => Reads(constant).Select(each => each.Read);

    /// <summary>Each constant <paramref name="constant"/> reads, in the sizes of its type and in its value, with the node that reads it.</summary>
    private static IEnumerable<(HirNode Node, HirConst Read)> Reads(HirConst constant)
    {
        foreach (var node in constant.Nodes)
        {
            if (Named.Constant(node) is { } read)
            {
                yield return (node, read);
            }
        }
    }
}
