using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir;

/// <summary>
/// What a web actor adds to an actor, as Http.ck declares its traits. A web actor routes one path, held in its field
/// `path`, and its verb `get` is a receive of `Request`, which <see cref="ActorDesugaring"/> reads with the actor's other
/// receives. Http.ck hears the transport: it takes each request, answers one no web actor routes and one of an unknown
/// verb, and stops every web actor once the transport closed. This adds only what is the program's own: the path each
/// web actor routes, the routing table, which knows the web actors, and the listener the roster keeps. The actor
/// <code>
/// actor Hello { let path: String = "/hello"; fn get(r: Request) -> Unit { … } }
/// </code>
/// listed in a config, adds
/// <code>
/// impl Routed&lt;Hello&gt; { fn path() -> String = path }
/// impl Routing&lt;Listed&gt; {
///   fn route(actor.request: Request) effect Supervisor -> Bool {
///     if actor.request.path == Routed&lt;Hello&gt;::path() { Supervisor::send&lt;Hello&gt;(actor.request); true } else { false }
///   }
///   fn stop() effect Supervisor -> Unit { Supervisor::stop&lt;Hello&gt;(); }
/// }
/// state config::listener { let mut roster.listener: Listener = Listener { poller: None }; }
/// </code>
/// and the roster keeps `roster.listener` in the state `config::listener`: its `start` ends with
/// `mut roster.listener with Listening&lt;Listener&gt;::listen();`, and its `serve` begins with
/// `Listening&lt;Listener&gt;::hear&lt;Listed&gt;(roster.listener, if Actor&lt;Hello&gt;::busy() { true } else { false });`,
/// which routes through the routing table at `Listed`, so the event loop sleeps in the kernel while no actor has work.
/// </summary>
public static class WebDesugaring
{
    /// <summary>The verb a web actor answers a GET with: its `get`.</summary>
    public const string Verb = "get";

    /// <summary>The field a web actor holds the path it routes in.</summary>
    public const string PathField = "path";

    /// <summary>The type a verb takes, as Http.ck declares it.</summary>
    public const string RequestType = "Request";

    /// <summary>The type a web actor's `path` is.</summary>
    public const string PathType = "String";

    private const string RoutedTrait = "Routed";
    private const string RoutingTrait = "Routing";
    private const string ListeningTrait = "Listening";
    private const string ListenerRecord = "Listener";
    private const string PollerField = "poller";
    private const string NoneVariant = "None";
    private const string Route = "route";
    private const string Stop = "stop";
    private const string Listen = "listen";
    private const string Hear = "hear";
    private const string Mut = "mut";

    /// <summary>The state the roster keeps its listener in, which no source names.</summary>
    private const string ListenerState = "config::listener";

    private const string Listener = "roster.listener";
    private const string Request = "actor.request";

    /// <summary>`impl Routed&lt;A&gt; { fn path() -> String = path }`, the path web actor A routes, read from its state.</summary>
    public static HirImpl Routed(Synthesis make, string actor, HirState state)
    {
        var path = make.Fn(PathField, [], effect: null, make.Type(PathType), make.Block([], make.Name(PathField)));
        return make.Impl(make.Type(RoutedTrait, [make.Type(actor)]), [path], state);
    }

    /// <summary>
    /// The state of the roster of a config that lists the web actors <paramref name="served"/>, which holds its listener,
    /// unpolled until its start listens; null when it lists none, and the roster keeps no state.
    /// </summary>
    public static HirState? Listened(Synthesis make, IReadOnlyList<string> served)
    {
        if (served.Count == 0)
        {
            return null;
        }

        var listener = new HirStateField(make.Span, make.Word(Mut), make.Word(Listener), make.Type(ListenerRecord), Unpolled(make));
        return make.State(make.Span, make.Word(ListenerState), [listener]);
    }

    /// <summary>`Listener { poller: None }`, a listener no epoll instance watches, until the roster's start listens.</summary>
    private static HirRecord Unpolled(Synthesis make) => new(make.Span, [make.Segment(ListenerRecord)],
        [new HirFieldValue(make.Span, make.Word(PollerField), make.Name(NoneVariant))]);

    /// <summary>`mut roster.listener with Listening&lt;Listener&gt;::listen();`, which ends the roster's start.</summary>
    public static HirStatement Listens(Synthesis make) => make.Write(make.Name(Listener), make.Call(Listening(make), make.Segment(Listen), []));

    /// <summary>
    /// `Listening&lt;Listener&gt;::hear&lt;Listed&gt;(roster.listener, busy);`, the roster's hearing of the transport,
    /// which begins each round and routes each request through the routing table at `Listed`. The listener waits for the
    /// transport only while no actor of <paramref name="listed"/> is busy.
    /// </summary>
    public static HirStatement Hears(Synthesis make, IReadOnlyList<string> listed)
    {
        var hear = make.Segment(Hear, [make.Type(ActorDesugaring.ListedType)]);
        return make.Statement(make.Call(Listening(make), hear, [make.Name(Listener), Busy(make, listed)]));
    }

    /// <summary>`Listening&lt;Listener&gt;`, the trait the roster listens and hears through.</summary>
    private static HirPathSegment Listening(Synthesis make) => make.Segment(ListeningTrait, [make.Type(ListenerRecord)]);

    /// <summary>
    /// `impl Routing&lt;Listed&gt;`, the routing table of the web actors <paramref name="served"/>: its `route` sends a
    /// request to the first of them whose path it names and answers whether one does, and its `stop` stops each of them.
    /// </summary>
    public static HirImpl Routing(Synthesis make, IReadOnlyList<string> served)
    {
        HirExpression routed = make.Bool(false);
        for (var index = served.Count - 1; index >= 0; index--)
        {
            var path = make.Call(make.Segment(RoutedTrait, [make.Type(served[index])]), make.Segment(PathField), []);
            var sent = make.Call(make.Segment(ActorDesugaring.SupervisorEffect), make.Segment(ActorDesugaring.SendOperation, [make.Type(served[index])]), [make.Name(Request)]);
            routed = make.If(make.Equal(make.Field(make.Name(Request), PathField), path), make.Block([make.Statement(sent)], make.Bool(true)), make.Block([], routed));
        }

        var stops = new List<HirStatement>();
        foreach (var actor in served)
        {
            stops.Add(make.Statement(make.Call(make.Segment(ActorDesugaring.SupervisorEffect), make.Segment(ActorDesugaring.StopOperation, [make.Type(actor)]), [])));
        }

        var route = make.Fn(Route, [make.Parameter(Request, make.Type(RequestType))], ActorDesugaring.SupervisorEffect, make.Type(LanguageNames.Bool),
            make.Block([], routed));
        var stop = make.Fn(Stop, [], ActorDesugaring.SupervisorEffect, make.Type(LanguageNames.Unit), make.Block(stops));
        return make.Impl(make.Type(RoutingTrait, [make.Type(ActorDesugaring.ListedType)]), [route, stop], state: null);
    }

    /// <summary>Whether an actor of <paramref name="listed"/> has work for a later round: `Actor&lt;A&gt;::busy()` of the first, or of the next.</summary>
    private static HirExpression Busy(Synthesis make, IReadOnlyList<string> listed)
    {
        HirExpression busy = make.Bool(false);
        for (var index = listed.Count - 1; index >= 0; index--)
        {
            var asked = make.Call(make.Segment(ActorDesugaring.ActorTrait, [make.Type(listed[index])]), make.Segment(ActorDesugaring.Busy), []);
            busy = make.If(asked, make.Block([], make.Bool(true)), make.Block([], busy));
        }

        return busy;
    }
}
