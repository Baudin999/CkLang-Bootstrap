using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The config file, `config { effects: [ … ], actors: [ … ] }`: one value of the record `Config`, which the compiler
/// declares beside it, so the language reads and checks the value as it does every value. The config file is the module
/// `config`, which no other file reaches, and it holds these types and its value:
/// <code>
/// record Config { effects: List&lt;EffectConfig, 2&gt;, actors: List&lt;ActorConfig, 1&gt; }
/// data ConsoleProvider { | StdioConsole }
/// data MeterProvider { | Gauge | Doubled }
/// data EffectConfig { | Console { provider: ConsoleProvider } | Meter { provider: MeterProvider } }
/// data ActorConfig { | Counter }
/// </code>
/// `ActorConfig` has a variant for each actor of the project, and `EffectConfig` one for each effect a module provides,
/// whose `provider` has a variant for each module that provides it. A list holds each variant once at most, so its
/// capacity is the number of its variants; a project of no actor has no `actors`. The value is data: a record or a list of data, a variant by its name or its
/// path, or a literal. What it says is read from it as written: the actors the Supervisor starts, in the order it lists
/// them, and the provider it chooses for each effect. An actor or an effect it lists twice, and an actor it does not
/// list, are its own refusals; a name that is no variant of its place is the language's.
/// </summary>
public sealed class ConfigDesugaring(ErrorSink sink, IReadOnlyList<ActorDecl> actors, IReadOnlyList<ConfigDesugaring.Provided> effects)
{
    public const string ConfigType = "Config";
    public const string EffectsField = "effects";
    public const string ActorsField = "actors";
    public const string ProviderField = "provider";
    private const string EffectConfigType = "EffectConfig";
    private const string ActorConfigType = "ActorConfig";

    /// <summary>The ending of the name of the type of an effect's providers, as `MeterProvider`.</summary>
    private const string ProviderType = "Provider";

    /// <summary>An effect and each module that provides it, in the order their files come.</summary>
    public sealed record Provided(string Effect, IReadOnlyList<string> Providers);

    /// <summary>Each effect <paramref name="files"/> declare that a module of them provides, in the order they declare it.</summary>
    public static IReadOnlyList<Provided> Effects(IReadOnlyList<SourceFile> files)
    {
        var provided = new List<Provided>();
        var declared = files.SelectMany(file => file.Items).OfType<EffectDecl>().Select(effect => effect.Name.Text).Distinct();
        foreach (var effect in declared)
        {
            var providers = files.Select(file => file.Module).Where(module => module.Effect?.Text == effect)
                .Select(module => module.Name.Text).Distinct().ToList();
            if (providers.Count > 0)
            {
                provided.Add(new Provided(effect, providers));
            }
        }

        return provided;
    }

    /// <summary>
    /// The file of <paramref name="config"/>, whose value writes <paramref name="fields"/>: the types the value is of, then
    /// the value. Each part of the value that is not data is refused.
    /// </summary>
    public HirFile File(ConfigFile config, IReadOnlyList<HirFieldValue> fields)
    {
        var make = new Synthesis(config.File, config.Span);
        var value = new HirRecord(Spans.Of(config), [make.Segment(ConfigType)], fields);
        RequireData(value);
        var items = Types(make);
        items.Add(new HirConfig(Spans.Of(config), make.Type(ConfigType), value, Listed(value), Chosen(value)));
        return new HirFile(Spans.Of(config), HirSide.Project, header: false, new HirModule(make.Span, config.Keyword, effect: null), items);
    }

    /// <summary>
    /// The actors the Supervisor starts: those <paramref name="config"/> lists, or none without one. An actor it does not
    /// list is refused at the actor, which the Supervisor would never start.
    /// </summary>
    public IReadOnlyList<string> Started(HirFile? config)
    {
        var listed = config?.Items.OfType<HirConfig>().Single().Actors ?? [];
        foreach (var actor in actors.Where(actor => !listed.Contains(actor.Name.Text)))
        {
            sink.Report(actor.Id, $"the config does not list the actor `{actor.Name.Text}`, so the Supervisor never starts it",
                $"Add it to the config's `{ActorsField}: [ … ]`, as `{actor.Name.Text}`.", ErrorCodes.ActorNotListed);
        }

        return listed;
    }

    /// <summary>
    /// The record `Config`, and the types its fields hold: `EffectConfig` and the type of the providers of each effect,
    /// and `ActorConfig`. A list of no variant gives nothing a meaning, so `Config` declares no field for it.
    /// </summary>
    private List<HirItem> Types(Synthesis make)
    {
        var fields = new List<HirFieldDecl>();
        var types = new List<HirItem>();
        if (effects.Count > 0)
        {
            var entries = new List<HirVariant>();
            foreach (var effect in effects)
            {
                var providers = effect.Effect + ProviderType;
                entries.Add(make.DataVariant(effect.Effect, [make.FieldDecl(ProviderField, make.Type(providers))]));
                types.Add(make.Data(providers, [.. effect.Providers.Select(provider => make.DataVariant(provider))]));
            }

            fields.Add(make.FieldDecl(EffectsField, List(make, EffectConfigType, entries.Count)));
            types.Add(make.Data(EffectConfigType, entries));
        }

        if (actors.Count > 0)
        {
            var entries = actors.Select(actor => make.DataVariant(actor.Name.Text)).ToList();
            fields.Add(make.FieldDecl(ActorsField, List(make, ActorConfigType, entries.Count)));
            types.Add(make.Data(ActorConfigType, entries));
        }

        return [make.Record(ConfigType, fields), .. types];
    }

    /// <summary>`List&lt;element, capacity&gt;`.</summary>
    private static HirNamedType List(Synthesis make, string element, int capacity) =>
        make.Type(ListType.ListName, [make.Type(element), make.Size(capacity.ToString(System.Globalization.CultureInfo.InvariantCulture))]);

    /// <summary>
    /// Refuses each part of <paramref name="value"/> that is not data: data is a record or a list of data, a variant by
    /// its name or its path, or a literal.
    /// </summary>
    private void RequireData(HirExpression value)
    {
        if (value is HirRecord record)
        {
            foreach (var field in record.Fields)
            {
                RequireData(field.Value);
            }

            return;
        }

        if (value is HirList list)
        {
            foreach (var element in list.Elements)
            {
                RequireData(element);
            }

            return;
        }

        if (value is HirName or HirPath or HirInteger or HirFraction or HirChar or HirBool or HirString)
        {
            return;
        }

        sink.Report(value.Span.Id, $"the config writes `{Spans.Text(value.Span)}`, which is no data",
            "The config is data: write records, lists, variants by their names and literals.", ErrorCodes.ConfigNotData);
    }

    /// <summary>The actors <paramref name="value"/> lists, in its order; one it lists again is refused at the entry and left out.</summary>
    private List<string> Listed(HirRecord value)
    {
        var listed = new List<string>();
        foreach (var entry in Entries(value, ActorsField))
        {
            var actor = Variant(entry);
            if (actors.All(declared => declared.Name.Text != actor))
            {
                continue;
            }

            if (listed.Contains(actor))
            {
                sink.Report(entry.Span.Id, $"the config lists `{actor}` twice", "An actor runs once: list it once.", ErrorCodes.ActorListedTwice);
                continue;
            }

            listed.Add(actor);
        }

        return listed;
    }

    /// <summary>
    /// The provider <paramref name="value"/> chooses for each effect it lists; an effect it lists again is refused at the
    /// entry and left out. A choice of no provider of its effect is left out too, which the checker refuses.
    /// </summary>
    private Dictionary<string, string> Chosen(HirRecord value)
    {
        var chosen = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var entry in Entries(value, EffectsField))
        {
            var effect = Variant(entry);
            if (effects.FirstOrDefault(provided => provided.Effect == effect) is not { } provided)
            {
                continue;
            }

            if (chosen.ContainsKey(effect))
            {
                sink.Report(entry.Span.Id, $"the config lists `{effect}` twice", "Choose one provider for each effect.", ErrorCodes.EffectListedTwice);
                continue;
            }

            if (entry is not HirRecord record)
            {
                continue;
            }

            var provider = record.Fields.FirstOrDefault(field => field.Name.Text == ProviderField);
            if (provider is null)
            {
                continue;
            }

            var module = Variant(provider.Value);
            if (provided.Providers.Contains(module))
            {
                chosen.Add(effect, module);
            }
        }

        return chosen;
    }

    /// <summary>The entries of the list <paramref name="value"/> writes in <paramref name="field"/>; none when it writes no list there, which the checker refuses.</summary>
    private static IReadOnlyList<HirExpression> Entries(HirRecord value, string field)
    {
        var written = value.Fields.FirstOrDefault(each => each.Name.Text == field);
        if (written?.Value is HirList list)
        {
            return list.Elements;
        }

        return [];
    }

    /// <summary>The name of the variant <paramref name="entry"/> names, or empty when it names none, which the checker refuses.</summary>
    private static string Variant(HirExpression entry) => entry switch
    {
        HirName name => name.Name.Text,
        HirPath path => path.Segments[^1].Name.Text,
        HirRecord record => record.Name[^1].Name.Text,
        _ => string.Empty,
    };
}
