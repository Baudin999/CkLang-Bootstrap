using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The config file, `config { effects: [ … ], actors: [ … ] }`: one value of the record `Config`, which the compiler
/// declares beside it, so the language reads and checks the value as it does every value. The config file is the module
/// `config`, which no other file reaches, and it holds these types and its value:
/// <code>
/// record Config { effects: List&lt;EffectConfig, size: 2&gt;, actors: List&lt;ActorConfig, size: 1&gt; }
/// data ConsoleProvider { | StdioConsole }
/// data MeterProvider { | Gauge | Doubled }
/// data EffectConfig { | Console { provider: ConsoleProvider } | Meter { provider: MeterProvider } }
/// data MailboxConfig { | UnorderedMailbox | OrderedMailbox }
/// data ActorConfig { | Counter { restartOnCrash: Bool, mailbox: MailboxConfig } }
/// </code>
/// A project with a web actor adds `port: u16` to `Config`, the port the host the program answers HTTP through listens
/// on. `ActorConfig` has a variant for each actor of the project, and `EffectConfig` one for each effect a module provides,
/// whose `provider` has a variant for each module that provides it. `MailboxConfig` has a variant for each type the
/// stdlib implements `Mailbox` at. An actor's `restartOnCrash` says whether the Supervisor restarts it when it crashes,
/// or stops it, and its `mailbox` which mailbox its calls live in; an entry writes either or neither, and the other is
/// its default: `Counter` is `Counter { restartOnCrash: true, mailbox: OrderedMailbox }`. A list holds each variant
/// once at most, so its capacity is the number of its variants; a project of no actor has no `actors`. The value is
/// data: a record or a list of data, a variant by its name or its path, or a literal. What it says is read from it as
/// written: the actors the Supervisor starts, in the order it lists them, with the crash policy of each, and the
/// provider it chooses for each effect. An actor or an effect it lists twice, and an actor it does not list, are its
/// own refusals; a name that is no variant of its place is the language's.
/// </summary>
public sealed class ConfigDesugaring(ErrorSink sink, IReadOnlyList<SourceFile> project, Providers providers, IReadOnlyList<string> mailboxes)
{
    public const string ConfigType = "Config";
    public const string EffectsField = "effects";
    public const string ActorsField = "actors";
    public const string ProviderField = "provider";
    public const string RestartOnCrashField = "restartOnCrash";
    public const string MailboxField = "mailbox";
    public const string PortField = "port";
    private const string PortType = "u16";
    private const string MailboxConfigType = "MailboxConfig";
    private const string EffectConfigType = "EffectConfig";
    private const string ActorConfigType = "ActorConfig";

    /// <summary>The ending of the name of the type of an effect's providers, as `MeterProvider`.</summary>
    private const string ProviderType = "Provider";

    /// <summary>The actors the project declares, in the order its files declare them.</summary>
    private readonly IReadOnlyList<ActorDecl> _actors = [.. project.SelectMany(file => file.Items).OfType<ActorDecl>()];

    /// <summary>
    /// The value of <paramref name="config"/>, whose record writes <paramref name="fields"/>, with what it says. Each part
    /// of the value that is not data is refused, and each actor and effect it lists twice.
    /// </summary>
    public HirConfig Value(ConfigFile config, IReadOnlyList<HirFieldValue> fields)
    {
        var make = new Synthesis(config.File, config.Span);
        var value = new HirRecord(Spans.Of(config), [make.Segment(ConfigType)], [.. fields.Select(Defaulted)]);
        RequireData(value);
        var listed = Listed(value);
        var chosen = Chosen(value);
        return new HirConfig(Spans.Of(config), make.Type(ConfigType), value, listed, chosen);
    }

    /// <summary>
    /// The environment the project builds in, the module `config`, as its config file writes it: the types the value
    /// of the file is of, then that value. Null without a config file. Its names reach the project's items as any
    /// project file's do.
    /// </summary>
    public HirFile? Environment((ConfigFile File, HirConfig Value)? config)
    {
        if (config is not var (file, value))
        {
            return null;
        }

        var make = new Synthesis(file.File, file.Span);
        List<HirItem> items = [.. Types(make), value];
        return new HirFile(Spans.Of(file), HirSide.Project, header: false, new HirModule(make.Span, file.Keyword, []), items);
    }

    /// <summary>
    /// The roster of <paramref name="listed"/>, `impl Roster&lt;Listed&gt;`, in a file of the module `config` of its
    /// own, made at <paramref name="config"/>, or, without a config file, at the `mod` line of <paramref
    /// name="manifest"/>. It reaches every actor of the project, as the config's `actors: [ … ]` names any of them, and
    /// routes requests to each of them that <paramref name="routes"/> names a web actor of.
    /// </summary>
    public static HirFile Roster(IReadOnlyList<string> listed, IReadOnlySet<string> routes, ConfigFile? config, SourceFile manifest)
    {
        var make = new Synthesis(manifest.File, manifest.Module.Span);
        if (config is not null)
        {
            make = new Synthesis(config.File, config.Span);
        }

        var module = new HirModule(make.Span, make.Word(Syntax.ConfigWord), []);
        IReadOnlyList<string> served = [.. listed.Where(routes.Contains)];
        return new HirFile(make.Span, HirSide.Project, header: false, module, ActorDesugaring.Roster(make, listed, served), roster: true);
    }

    /// <summary>
    /// The actors the Supervisor starts: those <paramref name="config"/> lists, or none without one. An actor it does not
    /// list is refused at the actor, which the Supervisor would never start.
    /// </summary>
    public IReadOnlyList<string> Started(HirConfig? config)
    {
        List<string> listed = [.. (config?.Actors ?? []).Select(actor => actor.Name)];
        foreach (var actor in _actors.Where(actor => !listed.Contains(actor.Name.Text)))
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
        if (providers.Effects.Count > 0)
        {
            var entries = new List<HirVariant>();
            foreach (var effect in providers.Effects)
            {
                var type = effect + ProviderType;
                entries.Add(make.DataVariant(effect, [make.FieldDecl(ProviderField, make.Type(type))]));
                types.Add(make.Data(type, [.. providers.Of(effect).Select(provider => make.DataVariant(provider))]));
            }

            fields.Add(make.FieldDecl(EffectsField, List(make, EffectConfigType, entries.Count)));
            types.Add(make.Data(EffectConfigType, entries));
        }

        if (_actors.Count > 0)
        {
            var entries = new List<HirVariant>();
            foreach (var actor in _actors)
            {
                var restarts = make.FieldDecl(RestartOnCrashField, make.Type(LanguageNames.Bool));
                var mailbox = make.FieldDecl(MailboxField, make.Type(MailboxConfigType));
                entries.Add(make.DataVariant(actor.Name.Text, [restarts, mailbox]));
            }

            fields.Add(make.FieldDecl(ActorsField, List(make, ActorConfigType, entries.Count)));
            types.Add(make.Data(MailboxConfigType, [.. mailboxes.Select(mailbox => make.DataVariant(mailbox))]));
            types.Add(make.Data(ActorConfigType, entries));
        }

        if (_actors.Any(actor => actor.Functions.Any(fn => fn.Name.Is(WebDesugaring.Verb))))
        {
            fields.Add(make.FieldDecl(PortField, make.Type(PortType)));
        }

        return [make.Record(ConfigType, fields), .. types];
    }


    /// <summary>`List&lt;element, size: capacity&gt;`.</summary>
    private static HirNamedType List(Synthesis make, string element, int capacity) =>
        make.List(make.Type(element), make.Size(capacity.ToString(System.Globalization.CultureInfo.InvariantCulture)));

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

    /// <summary>
    /// <paramref name="field"/> of the config, its entries written in full when it is `actors`: an entry that writes an
    /// actor's name alone, `Counter`, is `Counter { restartOnCrash: true, mailbox: OrderedMailbox }`, and one that
    /// writes a field takes the other's default. An entry that names no actor stays as written, for the checker to
    /// refuse.
    /// </summary>
    private HirFieldValue Defaulted(HirFieldValue field)
    {
        if (field.Name.Text != ActorsField || field.Value is not HirList list)
        {
            return field;
        }

        var entries = new List<HirExpression>();
        foreach (var entry in list.Elements)
        {
            entries.Add(Defaulted(entry));
        }

        return new HirFieldValue(field.Span, field.Name, new HirList(list.Span, entries));
    }

    /// <summary>
    /// The entry <paramref name="entry"/> of `actors` written in full: each field it does not write, `restartOnCrash`
    /// and `mailbox`, written with its default after the fields it writes.
    /// </summary>
    private HirExpression Defaulted(HirExpression entry)
    {
        if (!_actors.Any(actor => actor.Name.Text == Variant(entry)))
        {
            return entry;
        }

        var make = new Synthesis(entry.Span.File, entry.Span.Span);
        var defaults = new List<HirFieldValue>
        {
            new(make.Span, make.Word(RestartOnCrashField), make.Bool(true)),
            new(make.Span, make.Word(MailboxField), make.Name(ListedActor.DefaultMailbox)),
        };
        if (entry is HirName name)
        {
            return new HirRecord(name.Span, [new HirPathSegment(name.Span, name.Name, arguments: null)], defaults);
        }

        if (entry is HirPath path)
        {
            return new HirRecord(path.Span, path.Segments, defaults);
        }

        if (entry is HirRecord record)
        {
            var missing = defaults.Where(field => !record.Fields.Any(written => written.Name.Text == field.Name.Text));
            return new HirRecord(record.Span, record.Name, [.. record.Fields, .. missing]);
        }

        return entry;
    }

    /// <summary>The actors <paramref name="value"/> lists, in its order, each with its crash policy; one it lists again is refused at the entry and left out.</summary>
    private List<ListedActor> Listed(HirRecord value)
    {
        var declared = _actors.Select(actor => actor.Name.Text).ToList();
        var listed = Once(value, ActorsField, declared, "An actor runs once: list it once.", ErrorCodes.ActorListedTwice);
        return [.. listed.Select(each => new ListedActor(each.Name, RestartsOnCrash(each.Entry), Mailbox(each.Entry)))];
    }

    /// <summary>
    /// Whether the entry <paramref name="entry"/> restarts its actor when it crashes: the `restartOnCrash` it writes, or
    /// true when it writes no literal there, which the checker refuses.
    /// </summary>
    private static bool RestartsOnCrash(HirExpression entry)
    {
        var written = (entry as HirRecord)?.Fields.FirstOrDefault(field => field.Name.Text == RestartOnCrashField);
        if (written?.Value is HirBool policy)
        {
            return policy.Value;
        }

        return true;
    }

    /// <summary>
    /// The mailbox the entry <paramref name="entry"/> picks for its actor: the one its `mailbox` names, or the default
    /// when it names none of the stdlib's, which the checker refuses.
    /// </summary>
    private string Mailbox(HirExpression entry)
    {
        var written = (entry as HirRecord)?.Fields.FirstOrDefault(field => field.Name.Text == MailboxField);
        if (written is not null && mailboxes.Contains(Variant(written.Value)))
        {
            return Variant(written.Value);
        }

        return ListedActor.DefaultMailbox;
    }

    /// <summary>
    /// The provider <paramref name="value"/> chooses for each effect it lists; an effect it lists again is refused at the
    /// entry and left out. A choice of no provider of its effect is left out too, which the checker refuses.
    /// </summary>
    private Dictionary<string, string> Chosen(HirRecord value)
    {
        var chosen = new Dictionary<string, string>(StringComparer.Ordinal);
        var listed = Once(value, EffectsField, providers.Effects, "Choose one provider for each effect.", ErrorCodes.EffectListedTwice);
        foreach (var (entry, effect) in listed)
        {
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
            if (providers.Of(effect).Contains(module))
            {
                chosen.Add(effect, module);
            }
        }

        return chosen;
    }

    /// <summary>
    /// Each entry of the list <paramref name="value"/> writes in <paramref name="field"/> that names one of
    /// <paramref name="known"/> for the first time, with that name, in its order. An entry that names one again is
    /// refused at it with <paramref name="help"/> and <paramref name="code"/>; one that names none is the checker's.
    /// </summary>
    private List<(HirExpression Entry, string Name)> Once(HirRecord value, string field, IReadOnlyList<string> known,
        string help, string code)
    {
        var once = new List<(HirExpression Entry, string Name)>();
        foreach (var entry in Entries(value, field))
        {
            var name = Variant(entry);
            if (!known.Contains(name))
            {
                continue;
            }

            if (once.Any(each => each.Name == name))
            {
                sink.Report(entry.Span.Id, $"the config lists `{name}` twice", help, code);
                continue;
            }

            once.Add((entry, name));
        }

        return once;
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
