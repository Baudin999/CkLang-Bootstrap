namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `config { effects: [ … ], actors: [ … ] }`, the one value of a config file, of the record `Config` the compiler
/// declares beside it, and what the value says as it is written: the actors the Supervisor starts, in the order it
/// lists them, and the provider it chooses for each effect it lists. The value is data, so it declares no local.
/// </summary>
public sealed class HirConfig(HirSpan span, HirType type, HirRecord value, IReadOnlyList<ListedActor> actors,
    IReadOnlyDictionary<string, string> providers) : HirItem(span)
{
    /// <summary>`Config`, the record its value is of.</summary>
    public HirType Type { get; } = type;

    public HirRecord Value { get; } = value;

    /// <summary>The actors it lists, each an actor of the project, in its order, with its crash policy.</summary>
    public IReadOnlyList<ListedActor> Actors { get; } = actors;

    /// <summary>The module it chooses for each effect it lists, by the effect's name, each a provider of it.</summary>
    public IReadOnlyDictionary<string, string> Providers { get; } = providers;

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitConfig(this);
}
