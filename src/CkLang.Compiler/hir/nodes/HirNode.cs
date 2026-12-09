using System.Diagnostics.CodeAnalysis;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The shared body of every HIR node: the one small language the checker reads, built from the AST by
/// <see cref="Hir.HirBuilder"/> with every piece of syntactic sugar removed. A node takes what the source wrote through
/// its constructor and never changes it. What a pass settles for it later lies in its slots, each written once by its
/// own pass. Its span covers the span of every node it holds.
/// </summary>
[DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.PublicProperties | DynamicallyAccessedMemberTypes.NonPublicProperties
    | DynamicallyAccessedMemberTypes.PublicFields | DynamicallyAccessedMemberTypes.NonPublicFields)]
public abstract class HirNode(HirSpan span)
{
    public HirSpan Span { get; } = span;

    /// <summary>The place the node stands for, which a diagnostic and every later layer name it by.</summary>
    public SourceId Id { get; } = span.Id;

    /// <summary>The slots a pass writes on it, listed once.</summary>
    private IHirSlot[]? _slots;

    /// <summary>Every node it holds, in source order: one walk reaches the whole tree, whatever kind each node is.</summary>
    public IEnumerable<HirNode> Children
    {
        get
        {
            foreach (var part in Parts())
            {
                if (part is not null)
                {
                    yield return part;
                }
            }
        }
    }

    /// <summary>
    /// This node and every node under it, in source order, each as the walk reaches it. The walk keeps the nodes still
    /// to visit on a stack of its own, each node's children pushed last first, so a node costs the same at any depth.
    /// </summary>
    public IEnumerable<HirNode> Nodes
    {
        get
        {
            var pending = new Stack<HirNode>();
            pending.Push(this);
            while (pending.TryPop(out var node))
            {
                yield return node;
                var parts = node.Parts();
                for (var index = parts.Length - 1; index >= 0; index--)
                {
                    if (parts[index] is { } part)
                    {
                        pending.Push(part);
                    }
                }
            }
        }
    }

    /// <summary>
    /// This node and every node under it, in source order, each as the walk reaches it, with what lies around it: this
    /// node with <paramref name="around"/>, and each child with what <paramref name="inner"/> answers of its parent and
    /// what lies around that parent, asked once the parent is yielded. The walk keeps the nodes still to visit on a
    /// stack of its own, as <see cref="Nodes"/> does.
    /// </summary>
    public IEnumerable<(HirNode Node, T Around)> Walk<T>(T around, Func<HirNode, T, T> inner)
    {
        var pending = new Stack<(HirNode Node, T Around)>();
        pending.Push((this, around));
        while (pending.TryPop(out var visit))
        {
            yield return visit;
            var within = inner(visit.Node, visit.Around);
            var parts = visit.Node.Parts();
            for (var index = parts.Length - 1; index >= 0; index--)
            {
                if (parts[index] is { } part)
                {
                    pending.Push((part, within));
                }
            }
        }
    }

    /// <summary>The nodes it holds in source order, null where an optional one is absent. Each node lists all of them.</summary>
    protected abstract HirNode?[] Parts();

    /// <summary>Each name it bears, with the symbol the resolver wrote for it; read once the resolver's phase is sealed.</summary>
    public virtual IEnumerable<(Token Name, Symbol Symbol)> Names() => [];

    /// <summary>Each local it declares, with the declaration that owns it; read once the resolver's phase is sealed.</summary>
    public virtual IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [];

    /// <summary>
    /// The name of the one local the node declares and the place of that name, which every later layer names the local
    /// by, so two locals of one statement, or of one name in nested scopes, have two places; null for a node that
    /// declares none. Read once the resolver's phase is sealed.
    /// </summary>
    public (string Name, SourceId Place)? Declared => Owned().Select(local => local.Name).SingleOrDefault() is { } name
        ? (name.Text, Span.File.Place(name.Span))
        : null;

    /// <summary>The slots a pass writes on it, each of them.</summary>
    protected virtual IHirSlot[] Slots() => [];

    /// <summary>
    /// The slots it lists to the phases that seal them, listed once, which <see cref="SlotRule"/> holds to every
    /// slot it holds.
    /// </summary>
    internal IHirSlot[] Listed => _slots ??= Slots();

    /// <summary>
    /// Abandons this tree in <paramref name="phase"/>: every slot of that pass in it that is still unwritten takes the
    /// value it holds when its pass refused the tree, or does not read it. A slot without one throws, so only a slot made
    /// for it is abandoned.
    /// </summary>
    internal void Abandon(HirPhase phase)
    {
        foreach (var node in Nodes)
        {
            foreach (var slot in node.Listed)
            {
                slot.Abandon(phase);
            }
        }
    }

    /// <summary>Ends <paramref name="phase"/> for every slot of this tree.</summary>
    internal void Seal(HirPhase phase)
    {
        foreach (var node in Nodes)
        {
            foreach (var slot in node.Listed)
            {
                slot.Close(phase);
            }
        }
    }
}
