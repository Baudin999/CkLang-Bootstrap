using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// What an `actor` is in the core language, as Actors.ck and Mailboxes.ck declare its traits. It writes only what the
/// program alone says: the actor's shape, the frame of each await point, the receive that pauses and resumes there, and
/// the dispatch to its mailboxes. Where calls live, in which order they start and how they end is the stdlib's
/// `Mailbox`. The actor
/// <code>
/// actor Asker {
///   let mut seen: Int = 0;
///   fn receive&lt;Go, 8&gt;(go: Go) effect Supervisor -> Int { … await Supervisor::send&lt;Store&gt;(…) … }
/// }
/// </code>
/// is the record `Asker` of its state: `seen` and, apart from any name a program writes, `actor.stopped`,
/// `actor.crashed`, whether it crashed and waits for its restart, and one mailbox for each receive, of the impl the
/// config picks, `actor.mail0: OrderedMailbox&lt;Go, Asker.frame0, Int, slots: 8&gt;`, which starts as its impl's
/// `empty()`. Its calls are `Call&lt;Go, Asker.frame0, Int&gt;`. The frame of a receive that awaits is a data value whose tag is
/// the await point a call stopped at; its first variant stands for no await, the variant of each await point holds the
/// locals the call keeps across it, which the source declares without fields and the compiler lays out once it knows
/// them, and its last stands for a call that never goes on. A receive that never awaits keeps its frame in Unit:
/// <code>
/// data Asker.frame0 { | await.0 | await.1 { } | await.flushed }
/// impl Frames&lt;Asker.frame0&gt; { ready, standing, waits, release }  // by the await point and the actor it awaits
/// impl Receive&lt;Asker, Go, Asker.frame0, Int&gt; {
///   fn receive(go: Go, mut actor.call: Call&lt;Go, Asker.frame0, Int&gt;) { … }
/// }
/// impl Inbox&lt;Asker, Go&gt; {
///   fn post(actor.message: Go) -> MailTicket or MailboxFull = Mailbox::post(actor.mail0, 0, actor.message)
/// }
/// impl Answered&lt;Asker, Go, Int&gt; {
///   fn take(actor.slot: Int) -> Option&lt;Int&gt; = Mailbox::take(actor.mail0, actor.slot)
/// }
/// impl Actor&lt;Asker&gt; {
///   fn start() … { … }                                         // the actor's own, or one that does nothing
///   fn stop() effect Supervisor -> Unit = Supervisor::stop&lt;Asker&gt;()
///   fn stopped() -> Bool = actor.stopped
///   fn crashed() -> Bool = actor.crashed
///   fn crash() -> Unit { mut actor.crashed with true; }
///   fn flush() -> Unit { Mailbox::flush(actor.mail0); }
///   fn halt() -> Unit { mut actor.stopped with true; mut actor.mail0 with Mailbox::empty(); }
///   fn reset() -> Unit { mut actor.crashed with false; mut seen with 0; }
///   fn serve() effect Supervisor -> Bool {
///     if actor.crashed { Supervisor::restart&lt;Asker&gt;(); } else { }   // or stop, as the config writes it
///     Mailbox::turn&lt;Asker&gt;(actor.mail0);
///     if actor.stopped { false } else { true }
///   }
///   fn waits(actor.ticket: MailTicket) -> Bool = Mailbox::waits(actor.mail0, actor.ticket.slot)
///   fn release(actor.ticket: MailTicket) -> Unit { Mailbox::release(actor.mail0, actor.ticket.slot); }
/// }
/// </code>
/// where each `Mailbox` is the trait at the mailbox's type, its message, its frame and its answer. The receive's call
/// is its home, where its frame waits: nothing after the HIR knows an actor.
/// </summary>
public sealed class ActorDesugaring(ErrorSink sink, Func<FnDecl, (HirFn Fn, IReadOnlyList<TypeRef?> Awaited)> function,
    Func<LetStatement, HirStateField> written)
{
    public const string ActorTrait = "Actor";
    public const string ReceiveTrait = "Receive";
    public const string InboxTrait = "Inbox";
    public const string MailboxTrait = "Mailbox";
    public const string RosterTrait = "Roster";
    public const string ListedType = "Listed";
    public const string ActorsModule = "Actors";
    public const string SupervisorEffect = "Supervisor";
    public const string SendOperation = "send";
    public const string StopOperation = "stop";
    public const string AskOperation = "ask";
    public const string TakeAnswerOperation = "takeAnswer";

    /// <summary>
    /// The record of a ticket, as Actors.ck declares it: the mailbox of an actor and the slot of it a call awaits.
    /// </summary>
    public const string TicketRecord = "MailTicket";

    private const string AnsweredTrait = "Answered";
    private const string FramesTrait = "Frames";
    private const string CallRecord = "Call";
    private const string StandingData = "Standing";
    private const string MailboxFullRecord = "MailboxFull";

    private const string Start = "start";
    private const string Stop = StopOperation;
    private const string Restart = "restart";
    private const string StoppedQuery = "stopped";
    private const string CrashedQuery = "crashed";
    private const string Crash = "crash";
    private const string Flush = "flush";
    private const string Halt = "halt";
    private const string Reset = "reset";
    private const string Serve = "serve";
    private const string Turn = "turn";
    private const string Empty = "empty";
    private const string Receive = "receive";
    private const string Post = "post";
    private const string Waits = "waits";
    public const string Busy = "busy";
    private const string Release = "release";
    private const string Take = "take";
    private const string Ready = "ready";
    private const string Standing = "standing";

    /// <summary>The fields of a call that its home names: the ticket a paused call waits on, and its frame.</summary>
    private const string TicketField = "ticket";
    private const string FrameField = "frame";
    private const string MailboxField = "mailbox";
    private const string SlotField = "slot";

    /// <summary>The part of a mailbox that says how many calls it holds, as Mailboxes.ck declares it.</summary>
    private const string SlotsPart = "slots";

    /// <summary>Where a call stands in its frame, as the variants of Mailboxes.ck's `Standing` name it.</summary>
    private const string Unpaused = "Ready";
    private const string Paused = "Paused";
    private const string Never = "Never";

    private const string Stopped = "actor.stopped";
    private const string Crashed = "actor.crashed";
    private const string Mail = "actor.mail";
    private const string Served = "actor.served";
    private const string Called = "actor.call";
    private const string Message = "actor.message";
    private const string Ticket = "actor.ticket";
    private const string Frame = "actor.frame";
    private const string At = "actor.slot";
    private const string FrameName = ".frame";
    private const string Point = "await.";
    private const string Flushed = "await.flushed";
    private const string Mut = "mut";
    private const string Bool = LanguageNames.Bool;
    private const string Unit = LanguageNames.Unit;
    private const string Option = LanguageNames.Option;
    private const string One = "1";
    private const string Open = "{";

    /// <summary>
    /// A receive of an actor as the desugaring reads it: its function as written, its message's type and its slots, as
    /// `receive&lt;Tick, 8&gt;` writes them, its function built, and the actor each of its awaits sends to, in the
    /// order of their await points.
    /// </summary>
    private sealed record Receiving(FnDecl Function, TypeRef Message, Token Slots, int Index, HirFn Built, IReadOnlyList<TypeRef?> Awaited)
    {
        /// <summary>The type it answers, as its signature writes it.</summary>
        public TypeRef Returns => Function.Signature.Returns;

        /// <summary>
        /// Whether it answers a value: a receive that answers Unit is fire and forget, and no call awaits it.
        /// </summary>
        public bool Answers => Written(Returns) != Unit;

        /// <summary>Whether a call of it may stop at an await, so its frame is a data value of its own.</summary>
        public bool Awaits => Awaited.Count > 0;

        /// <summary>Whether a call of it awaits an actor, which the Supervisor answers.</summary>
        public bool AwaitsActor => Awaited.Any(actor => actor is not null);

        /// <summary>Its mailbox, the field `actor.mailI`.</summary>
        public string Mail => ActorDesugaring.Mail + Digits(Index);
    }

    /// <summary>
    /// The items <paramref name="actor"/> is: its type, its state, the frame of each receive that awaits and its impls,
    /// and, for a web actor, the path it routes; and whether it is a web actor, whose verb `get` and `path` are as Http.ck
    /// needs them, so the roster routes requests to it. <paramref name="listed"/> is its crash policy and its mailbox, as the
    /// config writes them. A function other than `start`, `receive` and the verb `get`, a receive that does not write
    /// its message's type, and a verb not written as `fn get(r: Request) -> Unit` or of an actor with no `path` of type
    /// `String`, are refused into the sink and left out.
    /// </summary>
    public (IReadOnlyList<HirItem> Items, bool Routes) Items(ActorDecl actor, ListedActor listed)
    {
        var make = new Synthesis(actor.File, actor.Span);
        var name = actor.Name.Text;
        var receives = new List<Receiving>();
        FnDecl? start = null;
        FnDecl? verb = null;
        foreach (var fn in actor.Functions)
        {
            if (fn.Name.Is(Start))
            {
                start = Started(actor, fn, start);
            }
            else if (fn.Name.Is(Receive))
            {
                Received(actor, fn, receives);
            }
            else if (fn.Name.Is(WebDesugaring.Verb))
            {
                verb = Verb(actor, fn, verb, receives);
            }
            else
            {
                Refuse(actor, fn);
            }
        }

        var shape = new Shape(make, name, listed.Mailbox);
        List<HirStateField> fields = [.. actor.Fields.Select(written)];
        fields.Add(new HirStateField(make.Span, make.Word(Mut), make.Word(Stopped), make.Type(Bool), make.Bool(false)));
        fields.Add(new HirStateField(make.Span, make.Word(Mut), make.Word(Crashed), make.Type(Bool), make.Bool(false)));
        foreach (var receive in receives)
        {
            fields.Add(new HirStateField(make.Span, make.Word(Mut), make.Word(receive.Mail), shape.Mailbox(receive), shape.Emptied(receive)));
        }

        var state = make.State(Spans.Written(actor.File, actor.Name.Span), actor.Name, fields);
        List<HirItem> items = [state.Record, state, Lifecycle(shape, start, listed.RestartsOnCrash, actor.Fields, receives, state)];
        foreach (var receive in receives)
        {
            if (receive.Awaits)
            {
                items.Add(FrameData(shape, receive));
                items.Add(FramesOf(shape, receive));
            }

            items.Add(make.Impl(make.Type(ReceiveTrait, [make.Type(name), .. shape.Kept(receive)]), [Homed(actor, shape, receive)], state));
            items.Add(make.Impl(make.Type(InboxTrait, [make.Type(name), HirTypes.Type(receive.Message)]), [PostTo(shape, receive)], state));
            if (receive.Answers)
            {
                items.Add(make.Impl(make.Type(AnsweredTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns)]),
                    [TakeFrom(shape, receive)], state));
            }
        }

        var routes = verb is not null && Pathed(actor, verb);
        if (routes)
        {
            items.Add(WebDesugaring.Routed(make, name, state));
        }

        return (items, routes);
    }

    /// <summary>
    /// The roster the config lists, `impl Roster&lt;Listed&gt;`, made in <paramref name="make"/>: its `start` starts
    /// each of <paramref name="listed"/> in order, and its `serve`, one round, serves each once, in order, and answers
    /// whether any still runs. When the config lists web actors, <paramref name="served"/>, the roster keeps the
    /// listener in a state of its own: its start ends listening on the transport, and each round begins hearing it, and
    /// the program sends a response through it, as <see cref="WebDesugaring"/> says. Its items: the roster, after that
    /// state and before that send, when it has them.
    /// </summary>
    public static IReadOnlyList<HirItem> Roster(Synthesis make, IReadOnlyList<string> listed, IReadOnlyList<string> served)
    {
        var starts = new List<HirStatement>();
        var serves = new List<HirStatement>();
        for (var index = 0; index < listed.Count; index++)
        {
            starts.Add(make.Statement(make.Call(make.Segment(ActorTrait, [make.Type(listed[index])]), make.Segment(Start), [])));
            serves.Add(make.Let(Served + index, make.Type(Bool), make.Call(make.Segment(ActorTrait, [make.Type(listed[index])]), make.Segment(Serve), [])));
        }

        HirExpression runs = make.Bool(false);
        for (var index = listed.Count - 1; index >= 0; index--)
        {
            runs = make.If(make.Name(Served + index), make.Block([], make.Bool(true)), make.Block([], runs));
        }

        var trait = make.Type(RosterTrait, [make.Type(ListedType)]);
        if (WebDesugaring.Listened(make, served) is not { } state)
        {
            var start = make.Fn(Start, [], effect: null, make.Type(Unit), make.Block(starts));
            var serve = make.Fn(Serve, [], effect: null, make.Type(Bool), make.Block(serves, runs));
            return [make.Impl(trait, [start, serve], state: null)];
        }

        starts.Add(WebDesugaring.Listens(make));
        serves.Insert(0, WebDesugaring.Hears(make, listed, served));
        var listens = make.Fn(Start, [], WebDesugaring.TransportEffect, make.Type(Unit), make.Block(starts));
        var hears = make.Fn(Serve, [], [SupervisorEffect, WebDesugaring.TransportEffect], make.Type(Bool), make.Block(serves, runs));
        return [state.Record, state, make.Impl(trait, [listens, hears], state), WebDesugaring.Sends(make)];
    }

    /// <summary>
    /// The mailboxes a config may pick for an actor: each type <paramref name="stdlib"/> implements `Mailbox` at, by
    /// its name, in the order the impls come.
    /// </summary>
    public static IReadOnlyList<string> Mailboxes(IReadOnlyList<SourceFile> stdlib)
    {
        var mailboxes = new List<string>();
        foreach (var impl in stdlib.SelectMany(file => file.Items).OfType<ImplDecl>())
        {
            if (impl.Trait is not NamedTypeRef { Name.Text: MailboxTrait, Arguments.Arguments: [{ Type: NamedTypeRef box }, ..] })
            {
                continue;
            }

            mailboxes.Add(box.Name.Text);
        }

        return mailboxes;
    }

    /// <summary>
    /// The types an actor's receives are written in, made in <see cref="Make"/>: the actor <see cref="Name"/>, and the
    /// mailbox impl <see cref="Chosen"/> the config picks for it.
    /// </summary>
    private sealed record Shape(Synthesis Make, string Name, string Chosen)
    {
        /// <summary>
        /// The message, the frame and the answer of a call of <paramref name="receive"/>: its frame data when it
        /// awaits, Unit when it never does.
        /// </summary>
        public IReadOnlyList<HirTypeArgument> Kept(Receiving receive)
        {
            HirNamedType frame = Make.Type(Unit);
            if (receive.Awaits)
            {
                frame = Make.Type(FrameOf(receive));
            }

            return [HirTypes.Type(receive.Message), frame, HirTypes.Type(receive.Returns)];
        }

        /// <summary>`Call&lt;M, F, R&gt;`, one call of <paramref name="receive"/>.</summary>
        public HirNamedType Call(Receiving receive) => Make.Type(CallRecord, Kept(receive));

        /// <summary>
        /// The mailbox of <paramref name="receive"/>, `OrderedMailbox&lt;M, F, R, slots: N&gt;`, of N slots.
        /// </summary>
        public HirNamedType Mailbox(Receiving receive) => Make.Type(Chosen, [.. Kept(receive), Make.Part(SlotsPart, Make.Size(receive.Slots))]);

        /// <summary>`Mailbox&lt;B, M, F, R&gt;`, the trait at the mailbox of <paramref name="receive"/>.</summary>
        public HirPathSegment Trait(Receiving receive) => Make.Segment(MailboxTrait, [Mailbox(receive), .. Kept(receive)]);

        /// <summary>
        /// `Mailbox&lt;B, M, F, R&gt;::method&lt;generics&gt;(arguments)` at the mailbox of <paramref name="receive"/>,
        /// which it takes first, as `actor.mail0`.
        /// </summary>
        public HirCall Calls(Receiving receive, string method, IReadOnlyList<HirExpression> arguments, IReadOnlyList<HirTypeArgument>? generics = null) =>
            Make.Call(Trait(receive), Make.Segment(method, generics), [Make.Name(receive.Mail), .. arguments]);

        /// <summary>
        /// `Mailbox&lt;B, M, F, R&gt;::empty()`, the mailbox of <paramref name="receive"/> with no call.
        /// </summary>
        public HirCall Emptied(Receiving receive) => Make.Call(Trait(receive), Make.Segment(Empty), []);

        /// <summary>The name of the data type the frame of <paramref name="receive"/> is: `Counter.frame0`.</summary>
        public string FrameOf(Receiving receive) => Name + FrameName + Digits(receive.Index);
    }

    /// <summary>
    /// `impl Actor&lt;A&gt;`: the actor's start, or one that does nothing, its stop, its stopped and crashed marks, its
    /// crash, its flush, its halt, its reset, its turn, whether it is busy, its waits and its release. Its turn begins with the policy the
    /// config writes in <paramref name="restartsOnCrash"/>, once the actor crashed: `Supervisor::restart&lt;A&gt;()`,
    /// or `Supervisor::stop&lt;A&gt;()` for an actor the config does not restart; then each mailbox takes its turn.
    /// </summary>
    private HirImpl Lifecycle(Shape shape, FnDecl? start, bool restartsOnCrash, IEnumerable<LetStatement> fields,
        IReadOnlyList<Receiving> receives, HirState state)
    {
        var make = shape.Make;
        var name = shape.Name;
        var started = start is null ? make.Fn(Start, [], effect: null, make.Type(Unit), make.Block([])) : function(start).Fn;
        var stop = make.Fn(Stop, [], SupervisorEffect, make.Type(Unit), make.Block([], Operation(make, Stop, name)));
        var stopped = make.Fn(StoppedQuery, [], effect: null, make.Type(Bool), make.Block([], make.Name(Stopped)));
        var crashed = make.Fn(CrashedQuery, [], effect: null, make.Type(Bool), make.Block([], make.Name(Crashed)));
        var crash = make.Fn(Crash, [], effect: null, make.Type(Unit), make.Block([make.Write(make.Name(Crashed), make.Bool(true))]));
        var policy = Stop;
        if (restartsOnCrash)
        {
            policy = Restart;
        }

        var halts = new List<HirStatement> { make.Write(make.Name(Stopped), make.Bool(true)) };
        var flushes = new List<HirStatement>();
        var serves = new List<HirStatement> { make.When(make.Name(Crashed), make.Block([make.Statement(Operation(make, policy, name))]), make.Block([])) };
        foreach (var receive in receives)
        {
            halts.Add(make.Write(make.Name(receive.Mail), shape.Emptied(receive)));
            flushes.Add(make.Statement(shape.Calls(receive, Flush, [])));
            serves.Add(make.Statement(shape.Calls(receive, Turn, [], [make.Type(name)])));
        }

        var flush = make.Fn(Flush, [], effect: null, make.Type(Unit), make.Block(flushes));
        var halt = make.Fn(Halt, [], effect: null, make.Type(Unit), make.Block(halts));
        var reset = make.Fn(Reset, [], effect: null, make.Type(Unit), make.Block(Resets(make, fields)));
        var runs = make.If(make.Name(Stopped), make.Block([], make.Bool(false)), make.Block([], make.Bool(true)));
        var serve = make.Fn(Serve, [], SupervisorEffect, make.Type(Bool), make.Block(serves, runs));
        var busy = make.Fn(Busy, [], effect: null, make.Type(Bool), make.Block([], Working(shape, receives)));
        var waits = make.Fn(Waits, [make.Parameter(Ticket, make.Type(TicketRecord))], effect: null, make.Type(Bool),
            OnTicket(shape, receives, receive => make.Block([], shape.Calls(receive, Waits, [Slot(make)])), make.Block([], make.Bool(false))));
        var release = make.Fn(Release, [make.Parameter(Ticket, make.Type(TicketRecord))], effect: null, make.Type(Unit),
            OnTicket(shape, receives, receive => make.Block([make.Statement(shape.Calls(receive, Release, [Slot(make)]))]), make.Block([])));
        return make.Impl(make.Type(ActorTrait, [make.Type(name)]),
            [started, stop, stopped, crashed, crash, flush, halt, reset, serve, busy, waits, release], state);
    }

    /// <summary>
    /// Whether the actor has work a later turn runs: none once it stopped; a crash its next turn answers; else a call of
    /// one of its mailboxes still to end, `Mailbox&lt;B, M, F, R&gt;::busy(actor.mail0)` or the next.
    /// </summary>
    private static HirIf Working(Shape shape, IReadOnlyList<Receiving> receives)
    {
        var make = shape.Make;
        HirExpression mails = make.Bool(false);
        foreach (var receive in receives.Reverse())
        {
            mails = make.If(shape.Calls(receive, Busy, []), make.Block([], make.Bool(true)), make.Block([], mails));
        }

        var live = make.If(make.Name(Crashed), make.Block([], make.Bool(true)), make.Block([], mails));
        return make.If(make.Name(Stopped), make.Block([], make.Bool(false)), make.Block([], live));
    }

    /// <summary>
    /// `Supervisor::operation&lt;A&gt;()`: the Supervisor's <paramref name="operation"/> at the actor
    /// <paramref name="name"/>.
    /// </summary>
    private static HirCall Operation(Synthesis make, string operation, string name) =>
        make.Call(make.Segment(SupervisorEffect), make.Segment(operation, [make.Type(name)]), []);

    /// <summary>
    /// The crash mark cleared, and each field of the actor that its functions write written back to the value its
    /// source declares, which a restarted actor starts with, as `mut seen with 0;`. A field no function writes holds
    /// that value still.
    /// </summary>
    private IReadOnlyList<HirStatement> Resets(Synthesis make, IEnumerable<LetStatement> fields)
    {
        var resets = new List<HirStatement> { make.Write(make.Name(Crashed), make.Bool(false)) };
        foreach (var field in fields)
        {
            if (field.Mut is null)
            {
                continue;
            }

            var declared = written(field);
            resets.Add(make.Write(make.Name(declared.Name.Text), declared.Value));
        }

        return resets;
    }

    /// <summary>`actor.ticket.slot`, the slot the ticket names.</summary>
    private static HirField Slot(Synthesis make) => make.Field(make.Name(Ticket), SlotField);

    /// <summary>
    /// The body of a method of `actor.ticket`: <paramref name="held"/> of the receive whose mailbox the ticket names.
    /// The Supervisor hands A only the ticket of a message it delivered into one of A's mailboxes, so the last receive
    /// is the one left when the ticket names none before it, and needs no test. An actor with no receive has no mailbox
    /// a ticket could name, and its body is <paramref name="unnamed"/>.
    /// </summary>
    private static HirBlock OnTicket(Shape shape, IReadOnlyList<Receiving> receives, Func<Receiving, HirBlock> held, HirBlock unnamed)
    {
        if (receives.Count == 0)
        {
            return unnamed;
        }

        var make = shape.Make;
        var mailboxes = held(receives[^1]);
        for (var index = receives.Count - 2; index >= 0; index--)
        {
            var receive = receives[index];
            var named = make.Equal(make.Field(make.Name(Ticket), MailboxField), make.Integer(Digits(receive.Index)));
            mailboxes = make.Block([], make.If(named, held(receive), mailboxes));
        }

        return mailboxes;
    }

    /// <summary>
    /// The receive of <paramref name="receive"/>, taking its call after its message, a mut parameter, which is its
    /// home: the frame of a call that stops at an await waits there, and the call goes on from it. It is the method
    /// `receive` of the trait, a verb's `get` among them, at the place its function's name is written; a diagnostic calls a
    /// verb by its `get`.
    /// </summary>
    private static HirFn Homed(ActorDecl actor, Shape shape, Receiving receive)
    {
        var built = receive.Built;
        var signature = built.Signature;
        var make = new Synthesis(actor.File, built.Span.Span);
        var home = new HirValueParameter(make.Span, make.Word(Mut), make.Word(Called), (shape with { Make = make }).Call(receive));
        var parameters = new HirParameterList<HirValueParameter>(make.Span, signature.Parameters.Open, [.. signature.Parameters.Parameters, home]);
        var homed = new HirSignature(make.Span, signature.Generics, parameters, signature.Where, signature.Row, signature.Returns);
        var named = new Token(TokenKind.Identifier, string.Empty, built.Name.Span.Start, Receive, built.Name.Span);
        Token? written = null;
        if (!built.Name.Is(Receive))
        {
            written = built.Name;
        }

        return new HirFn(built.Span, built.Test, named, built.Rec, homed, built.Body) { Home = new HirHome(home, TicketField, FrameField), Written = written };
    }

    /// <summary>
    /// `Inbox&lt;A, M&gt;::post`: the message posted into the mailbox of <paramref name="receive"/>, and the ticket of
    /// its call, or the `MailboxFull` the mailbox answered.
    /// </summary>
    private static HirFn PostTo(Shape shape, Receiving receive)
    {
        var make = shape.Make;
        var posted = shape.Calls(receive, Post, [make.Integer(Digits(receive.Index)), make.Name(Message)]);
        var answers = new HirUnionType(make.Span, [make.Type(TicketRecord), make.Type(MailboxFullRecord)]);
        return make.Fn(Post, [make.Parameter(Message, HirTypes.Type(receive.Message))], effect: null, answers, make.Block([], posted));
    }

    /// <summary>
    /// `Answered&lt;A, M, R&gt;::take`: the answer of the call in a slot of the mailbox of <paramref name="receive"/>.
    /// </summary>
    private static HirFn TakeFrom(Shape shape, Receiving receive)
    {
        var make = shape.Make;
        var answers = make.Type(Option, [HirTypes.Type(receive.Returns)]);
        return make.Fn(Take, [make.Parameter(At, make.Type(LanguageNames.Int))], effect: null, answers,
            make.Block([], shape.Calls(receive, Take, [make.Name(At)])));
    }

    /// <summary>
    /// `data A.frameI { | await.0 | await.1 { } … | await.flushed }`, the frame of a call of
    /// <paramref name="receive"/>: no await, then a variant for each await point, which the source declares without
    /// fields, then a call that never goes on.
    /// </summary>
    private static HirData FrameData(Shape shape, Receiving receive)
    {
        var make = shape.Make;
        var variants = FrameVariants(receive, variant => Variant(make, variant, fields: null),
            (variant, _) => Variant(make, variant, new HirParameterList<HirFieldDecl>(make.Span, make.Word(Open), [])),
            variant => Variant(make, variant, fields: null));
        return new HirData(make.Span, new HirTypeHead<HirTypeParameter>(make.Span, make.Word(shape.FrameOf(receive)), generics: null), variants);
    }

    /// <summary>
    /// `impl Frames&lt;A.frameI&gt;`, where a call of <paramref name="receive"/> stands in its frame: `ready`, the
    /// frame of a call still to start; `standing`, ready, paused at an await or never going on; and, at each await
    /// point, the Supervisor's `waits` and `release` of the actor that point awaits, on the ticket the call holds.
    /// </summary>
    private static HirImpl FramesOf(Shape shape, Receiving receive)
    {
        var make = shape.Make;
        HirNamedType Framed() => make.Type(shape.FrameOf(receive));
        HirExpression Stands(string standing) => make.Variant(StandingData, standing);
        HirBlock Awaited(int point, Func<TypeRef, HirBlock> paused, HirBlock otherwise)
        {
            if (receive.Awaited[point - 1] is not { } actor)
            {
                return otherwise;
            }

            return paused(actor);
        }

        HirCall Supervised(string operation, TypeRef actor) =>
            make.Call(make.Segment(SupervisorEffect), make.Segment(operation, [HirTypes.Type(actor)]), [make.Name(Ticket)]);

        var ready = make.Fn(Ready, [], effect: null, Framed(), make.Block([], make.Variant(shape.FrameOf(receive), PointOf(0))));
        var standing = make.Fn(Standing, [make.Parameter(Frame, Framed())], effect: null, make.Type(StandingData),
            make.Block([], FrameMatch(shape, receive, make.Block([], Stands(Unpaused)), _ => make.Block([], Stands(Paused)), make.Block([], Stands(Never)))));
        HirBlock Waiting(int point) => Awaited(point, actor => make.Block([], Supervised(Waits, actor)), make.Block([], make.Bool(false)));
        var waits = make.Fn(Waits, [make.Parameter(Frame, Framed()), make.Parameter(Ticket, make.Type(TicketRecord))], Effect(receive), make.Type(Bool),
            make.Block([], FrameMatch(shape, receive, make.Block([], make.Bool(false)), Waiting, make.Block([], make.Bool(false)))));
        HirBlock Releasing(int point) => Awaited(point, actor => make.Block([make.Statement(Supervised(Release, actor))]), make.Block([]));
        var release = make.Fn(Release, [make.Parameter(Frame, Framed()), make.Parameter(Ticket, make.Type(TicketRecord))], Effect(receive), make.Type(Unit),
            make.Block([new HirMatchStatement(FrameMatch(shape, receive, make.Block([]), Releasing, make.Block([])), ends: false)]));
        return make.Impl(make.Type(FramesTrait, [Framed()]), [ready, standing, waits, release], state: null);
    }

    /// <summary>
    /// The Supervisor, when <paramref name="receive"/> awaits an actor, which it asks and releases through it; else
    /// none.
    /// </summary>
    private static string? Effect(Receiving receive)
    {
        if (receive.AwaitsActor)
        {
            return SupervisorEffect;
        }

        return null;
    }

    /// <summary>
    /// What stands for each variant of the frame of <paramref name="receive"/>, in the order its data declares them:
    /// the call still to start or ended, <paramref name="unstarted"/>; each await point it stopped at,
    /// <paramref name="paused"/>, which takes the point too; and the call that never goes on,
    /// <paramref name="flushed"/>. Each takes the variant's name.
    /// </summary>
    private static List<T> FrameVariants<T>(Receiving receive, Func<string, T> unstarted, Func<string, int, T> paused, Func<string, T> flushed)
    {
        var all = new List<T> { unstarted(PointOf(0)) };
        for (var point = 1; point <= receive.Awaited.Count; point++)
        {
            all.Add(paused(PointOf(point), point));
        }

        all.Add(flushed(Flushed));
        return all;
    }

    /// <summary>
    /// The match on the frame `actor.frame` of a call of <paramref name="receive"/>, a block for each variant of it:
    /// <paramref name="unstarted"/>, <paramref name="paused"/> at an await point, which it takes, and
    /// <paramref name="flushed"/>.
    /// </summary>
    private static HirMatch FrameMatch(Shape shape, Receiving receive, HirBlock unstarted, Func<int, HirBlock> paused, HirBlock flushed)
    {
        var make = shape.Make;
        var owner = shape.FrameOf(receive);
        var arms = FrameVariants(receive, variant => make.VariantArm(owner, variant, unstarted),
            (variant, point) => make.VariantArm(owner, variant, paused(point)),
            variant => make.VariantArm(owner, variant, flushed));
        return make.Match(make.Name(Frame), arms);
    }

    private static HirVariant Variant(Synthesis make, string name, HirParameterList<HirFieldDecl>? fields) =>
        new(make.Span, new HirTypeHead<HirVariantParameter>(make.Span, make.Word(name), generics: null), fields);

    /// <summary>The variant of a frame for await point <paramref name="point"/>, 0 for none: `await.1`.</summary>
    private static string PointOf(int point) => Point + Digits(point);

    private static string Digits(int number) => number.ToString(System.Globalization.CultureInfo.InvariantCulture);

    /// <summary>
    /// The start of <paramref name="actor"/> once <paramref name="fn"/>, a `start`, is read after
    /// <paramref name="start"/>, the one read before it or null: <paramref name="fn"/>, unless it writes `&lt;…&gt;`,
    /// which a start takes no message for, or a start came before it; each refused into the sink and left out.
    /// </summary>
    private FnDecl? Started(ActorDecl actor, FnDecl fn, FnDecl? start)
    {
        if (fn.Signature.Takes is not null)
        {
            sink.Report(fn.Id, "an actor's `start` takes no message, so it writes no `<…>`",
                "Write `fn start() -> Unit`; a `receive<M, N>` takes a message.", ErrorCodes.StartTakes);
            return start;
        }

        if (start is not null)
        {
            sink.Report(fn.Id, $"`{actor.Name.Text}` declares its `start` twice, and the Supervisor starts an actor once",
                "Keep one `start`, and write all it does there.", ErrorCodes.ActorDeclaresTwice);
            return start;
        }

        return fn;
    }

    /// <summary>
    /// Adds the receive <paramref name="fn"/> of <paramref name="actor"/> declares to <paramref name="receives"/>, its
    /// function built, when it writes its message's type and, when it writes them, its slots, `receive&lt;Tick, 8&gt;`,
    /// one slot when it writes none, and takes one parameter written with that type. Refused into the sink and left out
    /// when it writes anything else, or when a receive before it names the message type as it is written.
    /// </summary>
    private void Received(ActorDecl actor, FnDecl fn, List<Receiving> receives)
    {
        var takes = fn.Signature.Takes?.Arguments ?? [];
        TypeRef message;
        Token slots;
        if (takes is [{ Type: { } bare }])
        {
            message = bare;
            slots = new Token(TokenKind.Integer, string.Empty, fn.Name.Span.Start, One, fn.Name.Span);
        }
        else if (takes is [{ Type: { } typed }, { Value: SizeRef sized }])
        {
            message = typed;
            slots = sized.Integer;
        }
        else
        {
            sink.Report(fn.Id, "a receive writes the type of the message it takes and its slots, as `receive<Tick, 8>`",
                "Write the message's type and how many messages its mailbox holds at once; without slots it holds one.", ErrorCodes.ReceiveTakes);
            return;
        }

        var written = Written(message);
        if (fn.Signature.Parameters.Parameters is not [{ Type: { } parameter }] || Written(parameter) != written)
        {
            sink.Report(fn.Id, $"this receive takes `{written}`, so its one parameter is a `{written}`",
                $"Write `fn receive<{written}, N>(message: {written})`, or name the type its parameter takes.", ErrorCodes.ReceiveParameter);
            return;
        }

        if (receives.Any(earlier => Written(earlier.Message) == written))
        {
            sink.Report(fn.Id, $"`{actor.Name.Text}` declares two receives of `{written}`, and each message type has one receive and one mailbox",
                "Keep one receive of it, and write all it does there.", ErrorCodes.ActorDeclaresTwice);
            return;
        }

        var (built, awaited) = function(fn);
        receives.Add(new Receiving(fn, message, slots, receives.Count, built, awaited));
    }

    /// <summary>
    /// The verb of <paramref name="actor"/> once <paramref name="fn"/>, a `get`, is read after <paramref name="verb"/>,
    /// the one read before it or null: <paramref name="fn"/>, a receive of `Request` in one slot added to
    /// <paramref name="receives"/>, unless it writes `&lt;…&gt;`, takes anything but one `Request`, answers anything but
    /// Unit, or a verb came before it, each refused into the sink and left out, or a receive before it takes `Request`,
    /// which <see cref="Received"/> refuses.
    /// </summary>
    private FnDecl? Verb(ActorDecl actor, FnDecl fn, FnDecl? verb, List<Receiving> receives)
    {
        if (fn.Signature.Takes is not null)
        {
            sink.Report(fn.Id, "a verb takes its requests in one slot, so `get` writes no `<…>`",
                "Write `fn get(r: Request) -> Unit`.", ErrorCodes.VerbTakes);
            return verb;
        }

        if (verb is not null)
        {
            sink.Report(fn.Id, $"`{actor.Name.Text}` declares `get` twice, and a web actor answers each verb once",
                "Keep one `get`, and write all it does there.", ErrorCodes.ActorDeclaresTwice);
            return verb;
        }

        if (fn.Signature.Parameters.Parameters is not [{ Type: { } request }] || Written(request) != WebDesugaring.RequestType)
        {
            sink.Report(fn.Id, "a verb takes the request it answers, so its one parameter is a `Request`",
                "Write `fn get(r: Request) -> Unit`.", ErrorCodes.VerbParameter);
            return verb;
        }

        if (Written(fn.Signature.Returns) != Unit)
        {
            sink.Report(fn.Id, $"`get` answers `{Written(fn.Signature.Returns)}`, but a verb answers its request with a response it sends, so it answers Unit",
                "Write `-> Unit`, and send the response with `response.send()`.", ErrorCodes.VerbAnswers);
            return verb;
        }

        if (receives.Any(earlier => Written(earlier.Message) == WebDesugaring.RequestType))
        {
            sink.Report(fn.Id, $"`{actor.Name.Text}` declares a receive of `{WebDesugaring.RequestType}` and the verb `get`, and each message type has one receive and one mailbox",
                "Keep the verb, and write all it does there.", ErrorCodes.ActorDeclaresTwice);
            return verb;
        }

        var (built, awaited) = function(fn);
        var slot = new Token(TokenKind.Integer, string.Empty, fn.Name.Span.Start, One, fn.Name.Span);
        receives.Add(new Receiving(fn, request, slot, receives.Count, built, awaited));
        return fn;
    }

    /// <summary>
    /// Whether <paramref name="actor"/>, whose verb is <paramref name="verb"/>, holds the path it routes: a field `path`
    /// of type `String`. An actor with none, or one of another type, is refused into the sink.
    /// </summary>
    private bool Pathed(ActorDecl actor, FnDecl verb)
    {
        var path = actor.Fields.FirstOrDefault(field => field.Name.Is(WebDesugaring.PathField));
        if (path is null)
        {
            sink.Report(verb.Id, $"`{actor.Name.Text}` answers `get` but routes no path, so no request reaches it",
                "Add the path it routes, as `let path: String = \"/hello\";`.", ErrorCodes.VerbWithoutPath);
            return false;
        }

        if (path.Type is not { } type || Written(type) != WebDesugaring.PathType)
        {
            sink.Report(path.Id, $"the path `{actor.Name.Text}` routes is a `{WebDesugaring.PathType}`, which a request's path is compared with",
                "Write `let path: String = \"/hello\";`.", ErrorCodes.PathNotString);
            return false;
        }

        return true;
    }

    /// <summary>A type as it is written, its spacing set aside, so two writings of one type compare alike.</summary>
    private static string Written(TypeRef type) => HirPrinter.Written(HirTypes.Type(type));

    /// <summary>
    /// Refuses <paramref name="fn"/>, a function of <paramref name="actor"/> that is no `start`, no `receive` and no `get`.
    /// </summary>
    private void Refuse(ActorDecl actor, FnDecl fn) =>
        sink.Report(fn.Id, $"`{actor.Name.Text}` declares `{fn.Name.Text}`, but an actor's functions are its `start`, its `receive`s and its verb `get`",
            "Write the work in `start`, in a `receive<M, N>` or in `get`, or in a function of the module, which they call.", ErrorCodes.ActorFunction);
}
