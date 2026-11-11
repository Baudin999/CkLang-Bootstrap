namespace CkLang.Compiler.Foundation;

/// <summary>
/// The strongly connected components of a directed graph, by Tarjan's algorithm, its nodes told apart by their own
/// equality: each component holds the nodes that reach one another, a cycle when it holds two nodes or more. The checker
/// reads its call cycles from them and the lowering into LIR its deepest call chain.
/// </summary>
public static class Cycles
{
    /// <summary>
    /// The components of the graph of <paramref name="nodes"/>, where <paramref name="next"/> answers the nodes each one
    /// leads to, every node in exactly one. A component comes after every component it leads to, so a caller's comes
    /// after its callees'. Within a component, the nodes keep the order of <paramref name="nodes"/>.
    /// </summary>
    public static IReadOnlyList<IReadOnlyList<T>> Of<T>(IReadOnlyList<T> nodes, Func<T, IEnumerable<T>> next) where T : notnull
    {
        var walk = new Walk<T>(nodes, next);
        foreach (var node in nodes)
        {
            if (!walk.Visited(node))
            {
                walk.Visit(node);
            }
        }

        return walk.Components;
    }

    private sealed class Walk<T>(IReadOnlyList<T> nodes, Func<T, IEnumerable<T>> next) where T : notnull
    {
        private readonly Dictionary<T, int> _order = Order(nodes);
        private readonly Dictionary<T, int> _index = new();
        private readonly Dictionary<T, int> _low = new();
        private readonly HashSet<T> _open = new();
        private readonly Stack<T> _pending = new();

        public List<IReadOnlyList<T>> Components { get; } = [];

        public bool Visited(T node) => _index.ContainsKey(node);

        /// <summary>Visits <paramref name="node"/> and every node it leads to not visited yet, and closes each component whose root it finds.</summary>
        public void Visit(T node)
        {
            _index[node] = _index.Count;
            _low[node] = _index[node];
            _pending.Push(node);
            _open.Add(node);
            foreach (var reached in next(node))
            {
                if (!Visited(reached))
                {
                    Visit(reached);
                    _low[node] = Math.Min(_low[node], _low[reached]);
                }
                else if (_open.Contains(reached))
                {
                    _low[node] = Math.Min(_low[node], _index[reached]);
                }
            }

            if (_low[node] == _index[node])
            {
                Components.Add(Close(node));
            }
        }

        /// <summary>The component <paramref name="root"/> is the root of, taken off the pending nodes, in the order of the nodes given.</summary>
        private List<T> Close(T root)
        {
            var component = new List<T>();
            T taken;
            do
            {
                taken = _pending.Pop();
                _open.Remove(taken);
                component.Add(taken);
            }
            while (!EqualityComparer<T>.Default.Equals(taken, root));

            return [.. component.OrderBy(member => _order.GetValueOrDefault(member, int.MaxValue))];
        }

        private static Dictionary<T, int> Order(IReadOnlyList<T> nodes)
        {
            var order = new Dictionary<T, int>();
            foreach (var node in nodes)
            {
                order.TryAdd(node, order.Count);
            }

            return order;
        }
    }
}
