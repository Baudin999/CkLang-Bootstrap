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
/// state config::listener { let mut roster.listener: Listener = Listener { poller: -1 }; }
/// impl Send&lt;Response&gt; { fn send(response: Response) effect Transport -> Unit = Transport::answer(response) }
/// </code>
/// and the roster keeps `roster.listener` in the state `config::listener`: its `start` ends with
/// `mut roster.listener with Listening&lt;Listener&gt;::listen(Transport::descriptor());`, and its `serve` begins with
/// <code>
/// if Listening&lt;Listener&gt;::ready(roster.listener) {
///   match Transport::take() {
///   | Some(actor.request) => if actor.request.path == Routed&lt;Hello&gt;::path() {
///       Supervisor::SendMessage&lt;Hello&gt;(actor.request);
///     } else {
///       Transport::answer(actor.request.unrouted());
///     }
///   | None => { Supervisor::stop&lt;Hello&gt;(); }
///   }
/// } else { }
/// </code>
/// so a request for a path no web actor routes is answered 404, and once the transport closes every web actor stops.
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
    private const string PollerField = "poller";
    private const string Descriptor = "descriptor";
    private const string Take = "take";
    private const string Answer = "answer";
    private const string Listen = "listen";
    private const string Ready = "ready";
    private const string Send = "send";
    private const string Unrouted = "unrouted";
    private const string Some = "Some";
    private const string None = "None";
    private const string Mut = "mut";
    private const string One = "1";

    /// <summary>The state the roster keeps its listener in, which no source names.</summary>
    private const string ListenerState = "config::listener";

    private const string Listener = "roster.listener";
    private const string Request = "actor.request";
    private const string Response = "actor.response";

    /// <summary>`impl Routed&lt;A&gt; { fn path() -> String = path }`, the path web actor A routes, read from its state.</summary>
    public static HirImpl Routed(Synthesis make, string actor, HirState state)
    {
        var path = make.Fn(PathField, [], effect: null, make.Type(PathType), make.Block([], make.Name(PathField)));
        return make.Impl(make.Type(RoutedTrait, [make.Type(actor)]), [path], state);
    }

    /// <summary>
    /// The state of the roster of a config that lists the web actors <paramref name="served"/>, which holds its listener
    /// and starts with none; null when it lists none, and the roster keeps no state.
    /// </summary>
    public static HirState? Listened(Synthesis make, IReadOnlyList<string> served)
    {
        if (served.Count == 0)
        {
            return null;
        }

        var none = new HirRecord(make.Span, [make.Segment(ListenerRecord)],
            [new HirFieldValue(make.Span, make.Word(PollerField), make.Integer(One, negative: true))]);
        var listener = new HirStateField(make.Span, make.Word(Mut), make.Word(Listener), make.Type(ListenerRecord), none);
        return make.State(make.Span, make.Word(ListenerState), [listener]);
    }

    /// <summary>`mut roster.listener with Listening&lt;Listener&gt;::listen(Transport::descriptor());`, which ends the roster's start.</summary>
    public static HirStatement Listens(Synthesis make)
    {
        var file = Transported(make, Descriptor, []);
        var listener = make.Call(make.Segment(ListeningTrait, [make.Type(ListenerRecord)]), make.Segment(Listen), [file]);
        return make.Write(make.Name(Listener), listener);
    }

    /// <summary>
    /// The roster's hearing of the transport, which begins each round: when the listener is ready, the request the
    /// transport takes goes to the web actor of <paramref name="served"/> whose path it names, or is answered as
    /// unrouted, and a transport that took none closed, so each web actor stops.
    /// </summary>
    public static HirStatement Hears(Synthesis make, IReadOnlyList<string> served)
    {
        HirBlock routed = make.Block([make.Statement(Transported(make, Answer, [make.Method(make.Name(Request), Unrouted)]))]);
        for (var index = served.Count - 1; index >= 0; index--)
        {
            var path = make.Call(make.Segment(RoutedTrait, [make.Type(served[index])]), make.Segment(PathField), []);
            var sent = make.Call(make.Segment(ActorDesugaring.SupervisorEffect), make.Segment(ActorDesugaring.SendOperation, [make.Type(served[index])]), [make.Name(Request)]);
            routed = make.Block([make.When(make.Equal(make.Field(make.Name(Request), PathField), path), make.Block([make.Statement(sent)]), routed)]);
        }

        var stops = new List<HirStatement>();
        foreach (var actor in served)
        {
            stops.Add(make.Statement(make.Call(make.Segment(ActorDesugaring.SupervisorEffect), make.Segment(ActorDesugaring.StopOperation, [make.Type(actor)]), [])));
        }

        var taken = make.Match(Transported(make, Take, []), [make.Arm(Some, Request, routed), make.Arm(None, binding: null, make.Block(stops))]);
        var ready = make.Call(make.Segment(ListeningTrait, [make.Type(ListenerRecord)]), make.Segment(Ready), [make.Name(Listener)]);
        return make.When(ready, make.Block([new HirMatchStatement(taken, ends: false)]), make.Block([]));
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
