using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker settled for each node of one kind, keyed by the node itself: an expression's type, the leaf an
/// operator reached, the `let` a name refers to. Lowering reads these and never works them out again.
/// </summary>
public sealed class NodeTable<TNode, TValue>
    where TNode : Node
{
    private readonly Dictionary<TNode, TValue> _values = new(ReferenceEqualityComparer.Instance);

    /// <summary>Records what the checker settled for a node and answers it.</summary>
    public TValue Note(TNode node, TValue value)
    {
        _values[node] = value;
        return value;
    }

    /// <summary>Whether the checker settled anything for <paramref name="node"/>.</summary>
    public bool Has(TNode node) => _values.ContainsKey(node);

    public TValue Of(TNode node) =>
        _values.TryGetValue(node, out var value)
            ? value
            : throw new InvalidOperationException($"the checker settled no {typeof(TValue).Name} for `{node}`");
}
