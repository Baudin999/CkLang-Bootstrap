using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir;

/// <summary>
/// What a web actor adds to an actor, as Http.ck declares its traits and its effect. A web actor routes one path, held
/// in its field `path`, and its verb `get` is a receive of `Request`, which <see cref="ActorDesugaring"/> reads with the
/// actor's other receives. This adds the program's part of the web: the path each web actor routes, the event loop's
/// listener, which the roster keeps, the routing of each request to the web actor whose path it names, and the send of
/// a response through the effect `Transport`. The stdlib never calls an effect, since the config picks its provider for
/// each program, so each call of `Transport` is written here, on the program's side. The actor
/// <code>
/// actor Hello { let path: String = "/hello"; fn get(r: Request) -> Unit { … } }
/// </code>
/// listed in a config, adds
/// <code>
/// impl Routed&lt;Hello&gt; { fn path() -> String = path }
/// state config::listener { let mut roster.listener: Listener = Listener { polled: false, poller: 0 }; }
/// impl Send&lt;Response&gt; { fn send(response: Response) effect Transport -> Unit = Transport::answer(response) }
/// </code>
/// and the roster keeps `roster.listener` in the state `config::listener`: its `start` ends with
/// `mut roster.listener with Listening&lt;Listener&gt;::listen(Transport::descriptor());`, and its `serve` begins with
/// <code>
/// if Listening&lt;Listener&gt;::ready(roster.listener, if Actor&lt;Hello&gt;::busy() { true } else { false }) {
///   match Transport::take() {
///   | actor.request: Request => if actor.request.path == Routed&lt;Hello&gt;::path() {
///       Supervisor::SendMessage&lt;Hello&gt;(actor.request);
///     } else {
///       Transport::answer(actor.request.unrouted());
///     }
///   | actor.refused: UnknownVerb => Transport::answer(actor.refused.refusal());
///   | TransportClosed => { Supervisor::stop&lt;Hello&gt;(); }
///   }
/// } else { }
/// </code>
/// so the event loop sleeps in the kernel while no actor has work, a request for a path no web actor routes is
/// answered 404, one of an unknown verb 501, and once the transport closes every web actor stops.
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

    /// <summary>The effect a request comes in and a response goes out through, as Http.ck declares it.</summary>
    public const string TransportEffect = "Transport";

    private const string RoutedTrait = "Routed";
    private const string SendTrait = "Send";
    private const string ListeningTrait = "Listening";
    private const string ListenerRecord = "Listener";
    private const string ResponseType = "Response";
    private const string PolledField = "polled";
    private const string PollerField = "poller";
    private const string Zero = "0";
    private const string UnknownVerb = "UnknownVerb";
    private const string TransportClosed = "TransportClosed";
    private const string Refusal = "refusal";
    private const string Descriptor = "descriptor";
    private const string Take = "take";
    private const string Answer = "answer";
    private const string Listen = "listen";
    private const string Ready = "ready";
    private const string Send = "send";
    private const string Unrouted = "unrouted";
    private const string Mut = "mut";

    /// <summary>The state the roster keeps its listener in, which no source names.</summary>
    private const string ListenerState = "config::listener";

    private const string Listener = "roster.listener";
    private const string Request = "actor.request";
    private const string Refused = "actor.refused";
    private const string Response = "actor.response";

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

    /// <summary>`Listener { polled: false, poller: 0 }`, a listener no epoll instance watches, until the roster's start listens.</summary>
    private static HirRecord Unpolled(Synthesis make) => new(make.Span, [make.Segment(ListenerRecord)],
        [new HirFieldValue(make.Span, make.Word(PolledField), make.Bool(false)), new HirFieldValue(make.Span, make.Word(PollerField), make.Integer(Zero))]);

    /// <summary>`mut roster.listener with Listening&lt;Listener&gt;::listen(Transport::descriptor());`, which ends the roster's start.</summary>
    public static HirStatement Listens(Synthesis make)
    {
        var file = Transported(make, Descriptor, []);
        var listener = make.Call(make.Segment(ListeningTrait, [make.Type(ListenerRecord)]), make.Segment(Listen), [file]);
        return make.Write(make.Name(Listener), listener);
    }

    /// <summary>
    /// The roster's hearing of the transport, which begins each round: when the listener is ready, what the transport
    /// takes is a request, which goes to the web actor of <paramref name="served"/> whose path it names or is answered
    /// as unrouted; one of an unknown verb, answered with its refusal; or the end of the transport, so each web actor
    /// stops. The listener waits for the transport only while no actor of <paramref name="listed"/> is busy.
    /// </summary>
    public static HirStatement Hears(Synthesis make, IReadOnlyList<string> listed, IReadOnlyList<string> served)
    {
        HirBlock routed = make.Block([make.Statement(Transported(make, Answer, [make.Method(make.Name(Request), Unrouted)]))]);
        for (var index = served.Count - 1; index >= 0; index--)
        {
            var path = make.Call(make.Segment(RoutedTrait, [make.Type(served[index])]), make.Segment(PathField), []);
            var sent = make.Call(make.Segment(ActorDesugaring.SupervisorEffect), make.Segment(ActorDesugaring.SendOperation, [make.Type(served[index])]), [make.Name(Request)]);
            routed = make.Block([make.When(make.Equal(make.Field(make.Name(Request), PathField), path), make.Block([make.Statement(sent)]), routed)]);
        }

        var refused = make.Block([make.Statement(Transported(make, Answer, [make.Method(make.Name(Refused), Refusal)]))]);
        var stops = new List<HirStatement>();
        foreach (var actor in served)
        {
            stops.Add(make.Statement(make.Call(make.Segment(ActorDesugaring.SupervisorEffect), make.Segment(ActorDesugaring.StopOperation, [make.Type(actor)]), [])));
        }

        HirMatchArm[] arms = [make.Side(Request, RequestType, routed), make.Side(Refused, UnknownVerb, refused), make.Case(TransportClosed, make.Block(stops))];
        var taken = make.Match(Transported(make, Take, []), arms);
        var ready = make.Call(make.Segment(ListeningTrait, [make.Type(ListenerRecord)]), make.Segment(Ready), [make.Name(Listener), Busy(make, listed)]);
        return make.When(ready, make.Block([new HirMatchStatement(taken, ends: false)]), make.Block([]));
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

    /// <summary>
    /// `impl Send&lt;Response&gt; { fn send(response: Response) effect Transport -> Unit = Transport::answer(response) }`,
    /// the send of a response through the transport.
    /// </summary>
    public static HirImpl Sends(Synthesis make)
    {
        var answered = Transported(make, Answer, [make.Name(Response)]);
        var send = make.Fn(Send, [make.Parameter(Response, make.Type(ResponseType))], TransportEffect, make.Type(LanguageNames.Unit), make.Block([], answered));
        return make.Impl(make.Type(SendTrait, [make.Type(ResponseType)]), [send], state: null);
    }

    /// <summary>`Transport::operation(arguments)`.</summary>
    private static HirCall Transported(Synthesis make, string operation, IReadOnlyList<HirExpression> arguments) =>
        make.Call(make.Segment(TransportEffect), make.Segment(operation), arguments);
}
