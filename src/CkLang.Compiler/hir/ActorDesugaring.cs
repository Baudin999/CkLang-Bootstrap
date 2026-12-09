using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// What an `actor` is in the core language, as Actors.ck declares its traits:
/// <code>
/// actor Asker {
///   let mut seen: Int = 0;
///   fn receive&lt;Go, 8&gt;(go: Go) effect Supervisor -> Int { … await Supervisor::SendMessage&lt;Store&gt;(…) … }
/// }
/// </code>
/// is the record `Asker` of its state: `seen` and, apart from any name a program writes, `actor.stopped`,
/// `actor.crashed`, whether it crashed and waits for its restart, and one ring `actor.mail0: List&lt;Asker.slot0,
/// 8&gt;` for each receive, its N slots each holding one call of it, with the ends of its queue, `actor.head0` and
/// `actor.tail0`, the first call still to start and the last sent, -1 for none, when N is more than one. A slot is the
/// plex of what its receive needs, and nothing else: the message; in a ring of more than one slot, `next`, the slot of
/// the call sent after it; for a receive that awaits, the ticket of the slot its call waits on; for a receive that
/// answers, whether the call ended and whether the Supervisor released the slot, whose awaiter is gone; for a receive
/// that answers or awaits, its frame, `Asker.frame0`, a data value whose tag is the await point the call stopped at,
/// or whether it was flushed; and for a receive that answers, its answer:
/// <code>
/// record Asker.slot0 { message: Go, next: Int, ticket: MailTicket, ended: Bool, released: Bool, frame: Asker.frame0, answer: Int }
/// data Asker.frame0 { | await.0 | await.1 { } | await.flushed }
/// </code>
/// Its first variant stands for no await: a call that is still to start, runs or ended; the variant of each await point
/// holds the locals the call keeps across it, which the source declares without fields and the compiler lays out once
/// it knows them, so the frame takes what its largest await point keeps; its last stands for a call that never goes on.
/// The program holds the state once, as one object; and these impls, each of whose methods reads and writes that state
/// by its bare names. Its `serve` keeps `actor.freed0`, the slots of the calls that ended whose answer nobody takes,
/// and clears them before the starts and once the turn is done, so no call that ended in the turn starts again. The
/// Supervisor stops an actor by its `flush` and then its `halt`, and restarts it by its `flush` and then its `reset`.
/// Its `crash`, which the Supervisor follows when a send finds a ring of it full, marks it crashed: a crashed actor
/// takes no call, `held`, until its next turn restarts it or stops it, as the config chooses, and the call of it that
/// runs while it crashes runs to its end and ends flushed, so its awaiter takes no answer. Its `flush`
/// flushes each call stopped at an await of an actor, as <see cref="Flushes"/> says: the Supervisor releases the slot
/// its ticket names, whose answer it will never take, and the call ends with no answer. Its `reset` writes each field
/// its functions write back to its declared value, and leaves the rings as they are, so the calls still to start run on
/// the fresh fields, in the order they were sent:
/// <code>
/// impl Actor&lt;Asker&gt; {
///   fn start() … { … }                                         // the actor's own, or one that does nothing
///   fn stop() effect Supervisor -> Unit = Supervisor::stop&lt;Asker&gt;()
///   fn stopped() -> Bool = actor.stopped
///   fn crash() -> Unit { mut actor.crashed with true; }
///   fn flush() effect Supervisor -> Unit { … }
///   fn halt() -> Unit { mut actor.stopped with true; mut actor.mail0 with []; mut actor.head0 with -1; mut actor.tail0 with -1; }
///   fn reset() -> Unit { mut actor.crashed with false; mut seen with 0; }
///   fn serve() -> Bool {
///     if actor.crashed { Supervisor::restart&lt;Asker&gt;(); } else { }   // or stop, as the config writes it
///     mut for (actor.slot, actor.at) in actor.mail0 {
///       if held { } else {
///         match actor.slot.frame {
///           | Asker.frame0::await.0 => { }
///           | Asker.frame0::await.1 => if Supervisor::Waits&lt;Store&gt;(actor.slot.ticket) { } else { runs }
///           | Asker.frame0::await.flushed => { }
///         }
///       }
///     }
///     starts                                                   // each call sent before the turn, in send order
///     if actor.stopped { false } else { true }
///   }
///   fn waits(actor.ticket: MailTicket) -> Bool =
///     if actor.ticket.ring == 0 { match actor.mail0[actor.ticket.slot] { | Some(actor.call) => if actor.call.ended { false } else { true } | None => false } } else { false }
///   fn release(actor.ticket: MailTicket) -> Unit =
///     if actor.ticket.ring == 0 { match actor.mail0[actor.ticket.slot] {
///       | Some(actor.call) => if actor.call.ended { mut actor.mail0 with actor.mail0.clear(actor.ticket.slot); } else { mut actor.mail0[actor.ticket.slot].released with true; }
///       | None => { } } } else { }
/// }
/// </code>
/// where `runs` is the call of the receive on the slot, and once it returns, unless the actor stopped or the call
/// stopped at an await, the call's end: `mut actor.slot.ended with true;` and its answer written, or the slot freed
/// when the Supervisor released it. When the actor stopped during the call, the call is flushed, and a call that
/// stopped at an await after that has the Supervisor release the slot its ticket names, as `flush` does. When the actor
/// crashed during the call, the call ends flushed, as <see cref="CrashedDuring"/> says. A receive that does not answer
/// has no `ended` to read, and frees the slot of a call that ended; one that does not await runs each call it holds.
/// Then:
/// <code>
/// impl Receive&lt;Asker, Go, Int, Asker.slot0, 8&gt; { fn receive(go: Go, actor.slot: Asker.slot0) … { … } }
/// impl Mailbox&lt;Asker, Go&gt; {
///   fn room() -> Bool = actor.mail0.pos() &lt; 8
///   fn post(actor.message: Go) -> MailTicket {
///     let actor.at: Int = actor.mail0.pos();
///     mut actor.mail0[actor.at].message with actor.message; … ended with false, released with false, frame with Asker.frame0::await.0 …
///     MailTicket { ring: 0, slot: actor.at }
///   }
/// }
/// impl Answered&lt;Asker, Go, Int&gt; {
///   fn take(actor.at: Int) -> Option&lt;Int&gt; = match actor.mail0[actor.at] {
///     | Some(actor.call) => { mut actor.mail0 with actor.mail0.clear(actor.at); match actor.call.frame { | Asker.frame0::await.flushed => None | … => Some(actor.call.answer) } }
///     | None => None }
/// }
/// </code>
/// the `Answered` of a receive that answers alone. A send is the copy of the message into the first free slot of its
/// ring, behind the tail of its queue. A turn of `serve`, while the actor runs, first runs on each call stopped at an
/// await once the Supervisor sees the slot it waits on filled, and not before; then starts each call sent before the
/// turn, in the order they were sent, whichever slot each lies in, as <see cref="Starts"/> follows the queue. A call
/// sent during the turn starts in the next. A call that ended frees its slot, but a receive that answers keeps its slot
/// until the awaiting call takes the answer, or until the Supervisor releases it because the awaiting call was flushed
/// with its actor: an answer already there is dropped then, and one still to come when its call ends. A halted actor's
/// rings and queues are emptied, and the Supervisor drops a message sent to it, as one that found a ring full: its
/// ticket is `RoundRobin::undelivered()`, which the Supervisor reads as flushed and passes to none of these methods. A
/// send to a receive that answers is awaited, and a plain send to it is refused: the answer type of a receive says
/// which of the two a send is, Unit for fire and forget. The receive's slot is its home, where its frame waits: nothing
/// after the HIR knows an actor.
/// </summary>
public sealed class ActorDesugaring(ErrorSink sink, Func<FnDecl, (HirFn Fn, IReadOnlyList<TypeRef?> Awaited)> function,
    Func<LetStatement, HirStateField> written)
{
    public const string ActorTrait = "Actor";
    public const string ReceiveTrait = "Receive";
    public const string MailboxTrait = "Mailbox";
    public const string AnsweredTrait = "Answered";
    public const string RosterTrait = "Roster";
    public const string ListedType = "Listed";
    public const string ActorsModule = "Actors";
    public const string SupervisorEffect = "Supervisor";
    public const string SendOperation = "SendMessage";
    public const string AskOperation = "Ask";
    public const string WaitsOperation = "Waits";
    public const string TakeAnswerOperation = "TakeAnswer";
    public const string ReleaseOperation = "Release";

    /// <summary>
    /// The record of a ticket, as Actors.ck declares it: the ring of an actor and the slot of it a call awaits.
    /// </summary>
    public const string TicketRecord = "MailTicket";

    public const string Start = "start";
    public const string Stop = "stop";
    public const string Flush = "flush";
    public const string Halt = "halt";
    public const string Reset = "reset";
    public const string Serve = "serve";
    public const string Receive = "receive";
    public const string Room = "room";
    public const string Post = "post";
    public const string Waits = "waits";
    public const string Take = "take";
    public const string Release = "release";
    public const string Restart = "restart";
    public const string Crash = "crash";
    public const string StoppedQuery = "stopped";

    /// <summary>
    /// The field of a slot that holds the ticket of the send its call waits on, in a receive that awaits.
    /// </summary>
    public const string TicketField = "ticket";

    /// <summary>The field of a slot that holds its call's frame, in a receive that awaits.</summary>
    public const string FrameField = "frame";

    /// <summary>The other fields of a slot, each where its receive needs it, and those of a ticket.</summary>
    private const string MessageField = "message";
    private const string EndedField = "ended";
    private const string ReleasedField = "released";
    private const string AnswerField = "answer";
    private const string NextField = "next";
    private const string RingField = "ring";
    private const string SlotField = "slot";

    private const string Stopped = "actor.stopped";
    private const string Crashed = "actor.crashed";
    private const string Mut = "mut";
    private const string Mail = "actor.mail";
    private const string Freed = "actor.freed";
    private const string Head = "actor.head";
    private const string Tail = "actor.tail";
    private const string Last = "actor.last";
    private const string Served = "actor.served";
    private const string Slot = "actor.slot";
    private const string At = "actor.at";
    private const string Call = "actor.call";
    private const string Message = "actor.message";
    private const string Answer = "actor.answer";
    private const string Ticket = "actor.ticket";
    private const string Frame = ".frame";
    private const string SlotName = ".slot";
    private const string Point = "await.";
    private const string Flushed = "await.flushed";
    private const string Some = "Some";
    private const string None = "None";
    private const string Bool = LanguageNames.Bool;
    private const string Int = LanguageNames.Int;
    private const string Unit = LanguageNames.Unit;
    private const string List = ListType.ListName;
    private const string Option = LanguageNames.Option;
    private const string Pos = "pos";
    private const string Clear = "clear";
    private const string Less = "<";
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

        /// <summary>
        /// Whether a call of it may stop at an await, so its slot keeps the call's ticket and its frame.
        /// </summary>
        public bool Awaits => Awaited.Count > 0;

        /// <summary>
        /// Whether its slot keeps a frame, which a call writes where the slot lies: one that awaits stops there, and one
        /// that answers says there whether its call was flushed, so its awaiter takes no answer; one that answers marks
        /// itself ended and writes its answer in the slot too. A turn reaches such a slot where it lies, and any other
        /// by a copy.
        /// </summary>
        public bool Frames => Answers || Awaits;

        /// <summary>
        /// Whether a call of it awaits an actor, so the walk of its ring resumes calls and its `serve` waits through
        /// the Supervisor. It differs from <see cref="Awaits"/> by an await whose operand names no actor, which the
        /// checker refuses.
        /// </summary>
        public bool AwaitsActor => Awaited.Any(actor => actor is not null);

        /// <summary>
        /// Whether its ring keeps the order its calls were sent in: a ring of more than one slot, where a send may land
        /// in front of one sent before it. A ring of one slot holds one call, which no other passes.
        /// </summary>
        public bool Queues => Slots.Text != One;
    }

    /// <summary>
    /// The items <paramref name="actor"/> is: its type, its state, the slot and the frame of each receive and its
    /// impls. <paramref name="restartsOnCrash"/> is its crash policy, as the config writes it. A function other than
    /// `start` and `receive`, and a receive that does not write its message's type, are refused into the sink and left
    /// out.
    /// </summary>
    public IReadOnlyList<HirItem> Items(ActorDecl actor, bool restartsOnCrash)
    {
        var make = new Synthesis(actor.File, actor.Span);
        var name = actor.Name.Text;
        var receives = new List<Receiving>();
        FnDecl? start = null;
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
            else
            {
                Refuse(actor, fn);
            }
        }

        List<HirStateField> fields = [.. actor.Fields.Select(written)];
        fields.Add(new HirStateField(make.Span, make.Word(Mut), make.Word(Stopped), make.Type(Bool), make.Bool(false), StateFieldRole.Stopped));
        fields.Add(new HirStateField(make.Span, make.Word(Mut), make.Word(Crashed), make.Type(Bool), make.Bool(false), StateFieldRole.Written));
        foreach (var receive in receives)
        {
            fields.Add(new HirStateField(make.Span, make.Word(Mut), make.Word(Mail + receive.Index), Ring(make, name, receive), new HirList(make.Span, []),
                StateFieldRole.Ring));
            if (receive.Queues)
            {
                fields.Add(QueueEnd(make, Head + receive.Index));
                fields.Add(QueueEnd(make, Tail + receive.Index));
            }
        }

        var state = make.State(Spans.Written(actor.File, actor.Name.Span), actor.Name, fields);
        List<HirItem> items = [state.Record, state, Lifecycle(make, name, start, restartsOnCrash, actor.Fields, receives, state)];
        foreach (var receive in receives)
        {
            if (receive.Frames)
            {
                items.Add(FrameData(make, name, receive));
            }

            items.Add(SlotRecord(make, name, receive));
            items.Add(make.Impl(make.Type(ReceiveTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns),
                SlotOf(make, name, receive), make.Size(receive.Slots)]), [Homed(actor, name, receive)], state));
            items.Add(make.Impl(make.Type(MailboxTrait, [make.Type(name), HirTypes.Type(receive.Message)]),
                [RoomOf(make, receive), PostTo(make, name, receive)], state));
            if (receive.Answers)
            {
                items.Add(make.Impl(make.Type(AnsweredTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns)]),
                    [TakeFrom(make, name, receive)], state));
            }
        }

        return items;
    }

    /// <summary>
    /// The roster the config lists, `impl Roster&lt;Listed&gt;`, made in <paramref name="make"/>: its `start` starts
    /// each of <paramref name="listed"/> in order, and its `serve`, one round, serves each once, in order, and answers
    /// whether any still runs.
    /// </summary>
    public static HirImpl Roster(Synthesis make, IReadOnlyList<string> listed)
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

        var start = make.Fn(Start, [], effect: null, make.Type(Unit), make.Block(starts));
        var serve = make.Fn(Serve, [], effect: null, make.Type(Bool), make.Block(serves, runs));
        return make.Impl(make.Type(RosterTrait, [make.Type(ListedType)]), [start, serve], state: null);
    }

    /// <summary>
    /// `impl Actor&lt;A&gt;`: the actor's start, or one that does nothing, its stop, its crash, its flush, its halt,
    /// its reset, its turn, its waits and its release. Its crash, which the Supervisor follows when a send finds a ring
    /// of the actor full, marks the actor crashed: it takes no call until its next turn, and a call of it that runs
    /// while it crashes runs to its end, and then ends flushed. Its turn begins with the policy the config writes in
    /// <paramref name="restartsOnCrash"/>, once the actor crashed: `Supervisor::restart&lt;A&gt;()`, or
    /// `Supervisor::stop&lt;A&gt;()` for an actor the config does not restart. The Supervisor stops an actor by its flush
    /// and then its halt, and restarts it by its flush and then its reset, which clears the mark.
    /// </summary>
    private HirImpl Lifecycle(Synthesis make, string name, FnDecl? start, bool restartsOnCrash, IEnumerable<LetStatement> fields,
        IReadOnlyList<Receiving> receives, HirState state)
    {
        var started = start is null ? make.Fn(Start, [], effect: null, make.Type(Unit), make.Block([])) : function(start).Fn;
        var stop = make.Fn(Stop, [], SupervisorEffect, make.Type(Unit), make.Block([], Operation(make, Stop, name)));
        var stopped = make.Fn(StoppedQuery, [], effect: null, make.Type(Bool), make.Block([], make.Name(Stopped)));
        var crash = make.Fn(Crash, [], effect: null, make.Type(Unit), make.Block([make.Write(make.Name(Crashed), make.Bool(true))]));
        var policy = Stop;
        if (restartsOnCrash)
        {
            policy = Restart;
        }

        var halts = new List<HirStatement> { make.Write(make.Name(Stopped), make.Bool(true)) };
        var flushes = new List<HirStatement>();
        var crashed = make.Statement(Operation(make, policy, name));
        var serves = new List<HirStatement> { make.When(make.Name(Crashed), make.Block([crashed]), make.Block([])) };
        foreach (var receive in receives)
        {
            flushes.AddRange(Flushes(make, name, receive));
            halts.Add(make.Write(make.Name(Mail + receive.Index), new HirList(make.Span, [])));
            if (receive.Queues)
            {
                halts.Add(make.Write(make.Name(Head + receive.Index), NoSlot(make)));
                halts.Add(make.Write(make.Name(Tail + receive.Index), NoSlot(make)));
            }
            serves.AddRange(Turn(make, name, receive));
        }

        // A receive that awaits an actor reaches the Supervisor from flush, which releases. Serve reaches it for every
        // actor, which it restarts or stops once crashed.
        string? supervised = null;
        if (receives.Any(receive => receive.AwaitsActor))
        {
            supervised = SupervisorEffect;
        }

        var flush = make.Fn(Flush, [], supervised, make.Type(Unit), make.Block(flushes));
        var halt = make.Fn(Halt, [], effect: null, make.Type(Unit), make.Block(halts));
        var reset = make.Fn(Reset, [], effect: null, make.Type(Unit), make.Block(Resets(make, fields)));
        var runs = make.If(make.Name(Stopped), make.Block([], make.Bool(false)), make.Block([], make.Bool(true)));
        var serve = make.Fn(Serve, [], SupervisorEffect, make.Type(Bool), make.Block(serves, runs));
        return make.Impl(make.Type(ActorTrait, [make.Type(name)]),
            [started, stop, stopped, crash, flush, halt, reset, serve, WaitsOn(make, receives), ReleaseOf(make, receives)], state);
    }

    /// <summary>
    /// `Supervisor::operation&lt;A&gt;()`: the Supervisor's <paramref name="operation"/> at the actor
    /// <paramref name="name"/>.
    /// </summary>
    private static HirCall Operation(Synthesis make, string operation, string name) =>
        make.Call(make.Segment(SupervisorEffect), make.Segment(operation, [make.Type(name)]), []);

    /// <summary>
    /// The flush of the ring of <paramref name="receive"/>, for a receive that awaits an actor: each call stopped at an
    /// await is flushed and never goes on. The Supervisor releases the slot its ticket names, whose answer it will
    /// never take, and the call ends flushed, with no answer. A call that runs, the one whose actor the Supervisor
    /// stops or restarts, is at no await: one that went on from an await took its answer, which freed the slot it
    /// waited on, and its entry wrote the frame's tag back to its first variant in the slot where it lies. So the walk
    /// flushes only the calls that never go on, and a call still to start stays, for a restarted actor to run:
    /// <code>
    /// let mut actor.freedI: List&lt;Int, N&gt; = [];
    /// mut for (actor.slot, actor.at) in actor.mailI {
    ///   match actor.slot.frame {
    ///     | A.frameI::await.1 => flushed                       // as FlushedCall says
    ///     | … => { }
    ///   }
    /// }
    /// frees
    /// </code>
    /// </summary>
    private static IReadOnlyList<HirStatement> Flushes(Synthesis make, string name, Receiving receive)
    {
        if (!receive.AwaitsActor)
        {
            return [];
        }

        IReadOnlyList<HirStatement> Flushing(TypeRef actor) => FlushedCall(make, name, receive, actor);
        var walk = make.MutFor(Slot, At, make.Name(Mail + receive.Index), make.Block([AtAwait(make, name, receive, Flushing)]));
        return [Freeing(make, receive), walk, .. Frees(make, receive)];
    }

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

    /// <summary>
    /// One turn of the ring of <paramref name="receive"/>, while the actor takes calls: first the walk of its slots
    /// that runs on each call stopped at an await once the Supervisor sees the slot it waits on filled, for a receive
    /// that awaits; then the start of each call sent before the turn, in the order they were sent, which the ring's
    /// queue keeps. A call that ended frees its slot before the starts, when it ended in the walk, or once the turn is
    /// done, so no call that ended this turn starts again. A receive that answers keeps the slot of an answer until the
    /// awaiting call takes it, and frees only one the Supervisor released. A call sent during the turn starts in the
    /// next.
    /// </summary>
    private static IReadOnlyList<HirStatement> Turn(Synthesis make, string name, Receiving receive)
    {
        var mail = Mail + receive.Index;
        var turn = new List<HirStatement> { Freeing(make, receive) };
        if (receive.AwaitsActor)
        {
            var resumes = make.When(Held(make), make.Block([]), make.Block(Due(make, name, receive)));
            turn.Add(make.MutFor(Slot, At, make.Name(mail), make.Block([resumes])));
            turn.AddRange(Frees(make, receive));
        }

        turn.AddRange(Starts(make, name, receive));
        turn.AddRange(Frees(make, receive));
        return turn;
    }

    /// <summary>
    /// `let mut actor.freedI: List&lt;Int, N&gt; = [];`, the slots of the calls of <paramref name="receive"/> that end,
    /// none yet.
    /// </summary>
    private static HirLet Freeing(Synthesis make, Receiving receive)
    {
        var freedType = make.Type(List, [make.Type(Int), make.Size(receive.Slots)]);
        return make.MutLet(Freed + receive.Index, freedType, new HirList(make.Span, []));
    }

    /// <summary>
    /// The slot of each call of <paramref name="receive"/> that ended since the last of these freed, and the list of
    /// them emptied, so no slot is freed twice:
    /// <code>
    /// for actor.at in actor.freedI { mut actor.mailI with actor.mailI.clear(actor.at); }
    /// mut actor.freedI with [];
    /// </code>
    /// </summary>
    private static IReadOnlyList<HirStatement> Frees(Synthesis make, Receiving receive)
    {
        var (mail, freed) = (Mail + receive.Index, Freed + receive.Index);
        var clear = make.Write(make.Name(mail), Cleared(make, mail, make.Name(At)));
        return [make.For(At, make.Name(freed), make.Block([clear])), make.Write(make.Name(freed), new HirList(make.Span, []))];
    }

    /// <summary>
    /// The start of each call of <paramref name="receive"/> sent before the turn, in the order they were sent. A ring
    /// of one slot holds one call, so the walk starts it when it is still to start. In a longer ring the queue runs
    /// from `actor.headI`, the first call still to start, through the `next` of each slot, to `actor.lastI`, the tail
    /// when the starts began, which names no call once that call started. Each pass reaches the head's slot by its
    /// index and starts its call, so a pass starts one call, and N passes start them all:
    /// <code>
    /// let mut actor.lastI: Int = actor.tailI;
    /// while&lt;N&gt; if held { false } else { if actor.lastI == -1 { false } else { if actor.headI == -1 { false } else { true } } } {
    ///   let actor.at: Int = actor.headI;
    ///   mut match actor.mailI[actor.at] {
    ///     | Some(actor.slot) => {
    ///       if actor.at == actor.lastI { mut actor.lastI with -1; } else { }
    ///       mut actor.headI with actor.slot.next;
    ///       if actor.headI == -1 { mut actor.tailI with -1; } else { }
    ///       runs
    ///     }
    ///     | None => { mut actor.lastI with -1; }
    ///   }
    /// }
    /// </code>
    /// The head names a filled slot while the queue holds a call, so the `None` arm only ends the starts. `held` is
    /// <see cref="Held"/>: once the actor stops or crashes, the starts end, and the calls still to start stay queued,
    /// for a restarted actor to run.
    /// </summary>
    private static IReadOnlyList<HirStatement> Starts(Synthesis make, string name, Receiving receive)
    {
        if (!receive.Queues)
        {
            var starts = make.When(Held(make), make.Block([]), make.Block(Unstarted(make, name, receive)));
            return [Walk(make, receive, make.Block([starts]))];
        }

        var (head, tail, last) = (Head + receive.Index, Tail + receive.Index, Last + receive.Index);
        HirWrite Ends() => make.Write(make.Name(last), NoSlot(make));
        var emptied = make.Write(make.Name(tail), NoSlot(make));
        List<HirStatement> started =
        [
            make.When(make.Equal(make.Name(At), make.Name(last)), make.Block([Ends()]), make.Block([])),
            make.Write(make.Name(head), make.Field(make.Name(Slot), NextField)),
            make.When(Empty(make, head), make.Block([emptied]), make.Block([])),
            .. Runs(make, name, receive),
        ];
        var arms = new List<HirMatchArm> { make.Arm(Some, Slot, make.Block(started)), make.Arm(None, null, make.Block([Ends()])) };
        var reached = new HirMatchStatement(Reach(make, receive, make.Index(make.Name(Mail + receive.Index), make.Name(At)), arms), ends: false);
        var queued = make.If(Empty(make, last), make.Block([], make.Bool(false)), make.Block([], Holds(make, head)));
        var due = make.If(Held(make), make.Block([], make.Bool(false)), make.Block([], queued));
        var pass = make.Block([make.Let(At, make.Type(Int), make.Name(head)), reached]);
        return [
            make.MutLet(last, make.Type(Int), make.Name(tail)),
            make.While(make.Integer(receive.Slots), due, pass),
        ];
    }

    /// <summary>
    /// The match on the slot of the ring of <paramref name="receive"/> at <paramref name="slot"/>, whose
    /// <paramref name="arms"/> bind it as `actor.slot`: a `mut match`, which writes the slot where it lies, for a
    /// receive that answers or awaits; the slot of any other holds what a call only reads, so a plain match copies it.
    /// </summary>
    private static HirMatch Reach(Synthesis make, Receiving receive, HirIndex slot, IReadOnlyList<HirMatchArm> arms)
    {
        if (receive.Frames)
        {
            return make.MutMatch(slot, arms);
        }

        return make.Match(slot, arms);
    }

    /// <summary>
    /// The walk of the ring of <paramref name="receive"/> by slot, `actor.slot` at `actor.at`, which runs
    /// <paramref name="body"/> at each filled one: a `mut for`, which writes the slot, for a receive that answers or
    /// awaits; the slot of any other is the message alone, which a call reads.
    /// </summary>
    private static HirLoop Walk(Synthesis make, Receiving receive, HirBlock body)
    {
        var mail = make.Name(Mail + receive.Index);
        if (receive.Frames)
        {
            return make.MutFor(Slot, At, mail, body);
        }

        return make.For(Slot, At, mail, body);
    }

    /// <summary>
    /// The call in the one slot of a ring of one slot, when it is still to start: any call there, for a receive that
    /// neither answers nor awaits, whose call ended frees the slot; one not ended, for one that answers; and one whose
    /// frame stands at no await point, for one that awaits.
    /// </summary>
    private static IReadOnlyList<HirStatement> Unstarted(Synthesis make, string name, Receiving receive)
    {
        IReadOnlyList<HirStatement> runs = Runs(make, name, receive);
        if (receive.Answers)
        {
            runs = [make.When(make.Field(make.Name(Slot), EndedField), make.Block([]), make.Block(runs))];
        }

        if (!receive.Awaits)
        {
            return runs;
        }

        return [FrameMatch(make, name, receive, make.Block(runs), _ => make.Block([]), make.Block([]))];
    }

    /// <summary>
    /// The queue of the ring of <paramref name="receive"/> with the call post writes at `actor.at` behind its tail: the
    /// call is the last, and the one that was last, or the head when none was, names it its next.
    /// </summary>
    private static IReadOnlyList<HirStatement> Queued(Synthesis make, Receiving receive)
    {
        var (mail, head, tail) = (Mail + receive.Index, Head + receive.Index, Tail + receive.Index);
        var behind = make.Write(make.Field(make.Index(make.Name(mail), make.Name(tail)), NextField), make.Name(At));
        return [
            make.Write(make.Field(make.Index(make.Name(mail), make.Name(At)), NextField), NoSlot(make)),
            make.When(Empty(make, tail), make.Block([make.Write(make.Name(head), make.Name(At))]), make.Block([behind])),
            make.Write(make.Name(tail), make.Name(At)),
        ];
    }

    /// <summary>
    /// `let mut name: Int = -1`, an end of a ring's queue, which names no call while the queue is empty.
    /// </summary>
    private static HirStateField QueueEnd(Synthesis make, string name) =>
        new(make.Span, make.Word(Mut), make.Word(name), make.Type(Int), NoSlot(make), StateFieldRole.Written);

    /// <summary>
    /// `-1`, the slot of no call, which an empty queue's head and tail and the last call's next name.
    /// </summary>
    private static HirInteger NoSlot(Synthesis make) => make.Integer(One, negative: true);

    /// <summary>`name == -1`: whether the queue end <paramref name="name"/> names no call.</summary>
    private static HirApply Empty(Synthesis make, string name) => make.Equal(make.Name(name), NoSlot(make));

    /// <summary>
    /// `if actor.stopped { true } else { actor.crashed }`: whether the actor takes no call now, stopped or crashed.
    /// </summary>
    private static HirIf Held(Synthesis make) => make.If(make.Name(Stopped), make.Block([], make.Bool(true)), make.Block([], make.Name(Crashed)));

    /// <summary>
    /// `if name == -1 { false } else { true }`: whether the queue end <paramref name="name"/> names a call.
    /// </summary>
    private static HirIf Holds(Synthesis make, string name) => make.If(Empty(make, name), make.Block([], make.Bool(false)), make.Block([], make.Bool(true)));

    /// <summary>
    /// The call of the slot the walk is at, of a receive that awaits, when it stopped at an await point: it runs on
    /// once the Supervisor sees that the slot it waits on is no longer waited on, filled or flushed, and not before. A
    /// call still to start, or one that ended, the starts and the end of the turn see to.
    /// </summary>
    private static IReadOnlyList<HirStatement> Due(Synthesis make, string name, Receiving receive)
    {
        IReadOnlyList<HirStatement> Resumed(TypeRef actor)
        {
            var waits = Supervised(make, WaitsOperation, actor);
            return [make.When(waits, make.Block([]), make.Block(Runs(make, name, receive)))];
        }

        return [AtAwait(make, name, receive, Resumed)];
    }

    /// <summary>
    /// The call of the receive on the slot the turn is at, and once it returns its end: <see cref="Abandoned"/> when
    /// its actor stopped during it, the call flushed when its actor crashed during it, so its awaiter takes no answer,
    /// and else <see cref="After"/>.
    /// </summary>
    private static IReadOnlyList<HirStatement> Runs(Synthesis make, string name, Receiving receive)
    {
        var call = make.Call(make.Segment(ReceiveTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns),
            SlotOf(make, name, receive), make.Size(receive.Slots)]), make.Segment(Receive), [make.Field(make.Name(Slot), MessageField), make.Name(Slot)]);
        HirStatement ran = make.Statement(call);
        if (receive.Answers)
        {
            ran = make.Let(Answer, HirTypes.Type(receive.Returns), call);
        }

        var ends = make.When(make.Name(Crashed), make.Block(CrashedDuring(make, name, receive)), make.Block(After(make, name, receive)));
        return [ran, make.When(make.Name(Stopped), make.Block(Abandoned(make, name, receive)), make.Block([ends]))];
    }

    /// <summary>
    /// The end of the call in `actor.slot` whose actor crashed while it ran: flushed, wherever it stands, at no await,
    /// at an await point, whose ticket it holds, or flushed already.
    /// </summary>
    private static IReadOnlyList<HirStatement> CrashedDuring(Synthesis make, string name, Receiving receive)
    {
        if (!receive.Awaits)
        {
            return FlushedCall(make, name, receive, awaited: null);
        }

        var unpaused = make.Block(FlushedCall(make, name, receive, awaited: null));
        HirBlock Paused(int point) => make.Block(FlushedCall(make, name, receive, receive.Awaited[point - 1]));
        return [FrameMatch(make, name, receive, unpaused, Paused, make.Block(FlushedCall(make, name, receive, awaited: null)))];
    }

    /// <summary>
    /// The call in `actor.slot` flushed, so it never goes on: when it stopped at an await of
    /// <paramref name="awaited"/>, the Supervisor releases the slot its ticket names, whose answer it will never take;
    /// its frame says flushed, for a receive that answers or awaits; and it ends with no answer, so the call that
    /// awaits it is flushed in turn.
    /// </summary>
    private static IReadOnlyList<HirStatement> FlushedCall(Synthesis make, string name, Receiving receive, TypeRef? awaited)
    {
        var flushed = new List<HirStatement>();
        if (awaited is not null)
        {
            flushed.Add(Released(make, awaited));
        }

        if (receive.Frames)
        {
            flushed.Add(make.Write(make.Field(make.Name(Slot), FrameField), make.Variant(FrameOf(name, receive), Flushed)));
        }

        flushed.AddRange(Ended(make, receive, answered: false));
        return flushed;
    }

    /// <summary>
    /// `Supervisor::Release&lt;B&gt;(actor.slot.ticket)`: the slot the call awaits on <paramref name="awaited"/> let
    /// go.
    /// </summary>
    private static HirStatement Released(Synthesis make, TypeRef awaited) => make.Statement(Supervised(make, ReleaseOperation, awaited));

    /// <summary>
    /// The call of the slot `actor.slot` whose actor stopped while it ran: when it stopped at an await of an actor, the
    /// Supervisor releases the slot its ticket names, whose answer it will never take. It is no
    /// <see cref="FlushedCall"/>: the halt emptied the ring, so no slot is left to mark flushed or to end, and the
    /// ticket is all that is let go. A call at no await holds no ticket, and a receive that awaits no actor holds none
    /// either.
    /// </summary>
    private static IReadOnlyList<HirStatement> Abandoned(Synthesis make, string name, Receiving receive)
    {
        if (!receive.AwaitsActor)
        {
            return [];
        }

        IReadOnlyList<HirStatement> LetGo(TypeRef actor) => [Released(make, actor)];
        return [AtAwait(make, name, receive, LetGo)];
    }

    /// <summary>
    /// The match on the frame of the slot `actor.slot`, which does <paramref name="paused"/> with the actor the call
    /// awaits when it stopped at an await point, and nothing for a call at no await or flushed. An await whose operand
    /// names no actor, which the checker refuses, does nothing either.
    /// </summary>
    private static HirMatchStatement AtAwait(Synthesis make, string name, Receiving receive, Func<TypeRef, IReadOnlyList<HirStatement>> paused)
    {
        HirBlock Point(int point)
        {
            if (receive.Awaited[point - 1] is not { } actor)
            {
                return make.Block([]);
            }

            return make.Block(paused(actor));
        }

        return FrameMatch(make, name, receive, make.Block([]), Point, make.Block([]));
    }

    /// <summary>
    /// `Supervisor::operation&lt;B&gt;(actor.slot.ticket)`: the Supervisor's <paramref name="operation"/> at the actor
    /// B the slot's call awaits, on its ticket.
    /// </summary>
    private static HirCall Supervised(Synthesis make, string operation, TypeRef actor) =>
        make.Call(make.Segment(SupervisorEffect), make.Segment(operation, [HirTypes.Type(actor)]), [make.Field(make.Name(Slot), TicketField)]);

    /// <summary>
    /// The end of a call that returned: its end with its answer, unless it stopped at an await point, where its frame
    /// waits, or it was flushed, which ends it with none.
    /// </summary>
    private static IReadOnlyList<HirStatement> After(Synthesis make, string name, Receiving receive)
    {
        if (!receive.Awaits)
        {
            return Ended(make, receive, answered: true);
        }

        var flushed = make.Block(Ended(make, receive, answered: false));
        return [FrameMatch(make, name, receive, make.Block(Ended(make, receive, answered: true)), _ => make.Block([]), flushed)];
    }

    /// <summary>
    /// The end of a call: its slot freed, unless the receive answers and the call that awaits it still holds its
    /// ticket: then the call is marked ended, which that call sees, and, when <paramref name="answered"/>, its answer
    /// is written, which that call takes. A flushed call has no answer, and its frame says so. A slot the Supervisor
    /// released has no awaiter, so its answer is dropped and the slot freed.
    /// </summary>
    private static IReadOnlyList<HirStatement> Ended(Synthesis make, Receiving receive, bool answered)
    {
        var freed = Freed + receive.Index;
        var free = make.Write(make.Index(make.Name(freed), make.Method(make.Name(freed), Pos)), make.Name(At));
        if (!receive.Answers)
        {
            return [free];
        }

        var ends = new List<HirStatement> { make.Write(make.Field(make.Name(Slot), EndedField), make.Bool(true)) };
        if (answered)
        {
            ends.Add(make.Write(make.Field(make.Name(Slot), AnswerField), make.Name(Answer)));
        }

        return [make.When(make.Field(make.Name(Slot), ReleasedField), make.Block([free]), make.Block(ends))];
    }

    /// <summary>`actor.mailN.clear(slot)`, the ring with the slot <paramref name="slot"/> names freed.</summary>
    private static HirCall Cleared(Synthesis make, string mail, HirExpression slot) => new(make.Span, make.Field(make.Name(mail), Clear), [slot]);

    /// <summary>
    /// `Actor&lt;A&gt;::waits`: whether the call in the slot a ticket names is still to end; none is once its slot is
    /// empty, as every slot is once the actor stopped.
    /// </summary>
    private static HirFn WaitsOn(Synthesis make, IReadOnlyList<Receiving> receives)
    {
        HirBlock Running(Receiving receive)
        {
            var running = make.If(make.Field(make.Name(Call), EndedField), make.Block([], make.Bool(false)), make.Block([], make.Bool(true)));
            return make.Block([], running);
        }

        var body = OnTicket(make, receives, Running, () => make.Block([], make.Bool(false)));
        return make.Fn(Waits, [make.Parameter(Ticket, make.Type(TicketRecord))], effect: null, make.Type(Bool), body);
    }

    /// <summary>
    /// `Actor&lt;A&gt;::release`: the slot a ticket names let go by the call that awaited it, which was flushed. A call
    /// that ended frees its slot now; one still to end is marked released, so that its end drops its answer and frees
    /// its slot. An empty slot holds nothing to let go, as none does once the actor stopped.
    /// </summary>
    private static HirFn ReleaseOf(Synthesis make, IReadOnlyList<Receiving> receives)
    {
        HirBlock LetGo(Receiving receive)
        {
            var mail = Mail + receive.Index;
            var free = make.Write(make.Name(mail), Cleared(make, mail, make.Field(make.Name(Ticket), SlotField)));
            var mark = make.Write(make.Field(make.Index(make.Name(mail), make.Field(make.Name(Ticket), SlotField)), ReleasedField), make.Bool(true));
            return make.Block([make.When(make.Field(make.Name(Call), EndedField), make.Block([free]), make.Block([mark]))]);
        }

        var body = OnTicket(make, receives, LetGo, () => make.Block([]));
        return make.Fn(Release, [make.Parameter(Ticket, make.Type(TicketRecord))], effect: null, make.Type(Unit), body);
    }

    /// <summary>
    /// The body of a method of `actor.ticket`: <paramref name="held"/> of the receive whose ring the ticket names, with
    /// the call in the slot it names bound as `actor.call`, which only a receive that answers holds for a ticket; and
    /// <paramref name="otherwise"/> once the slot is empty. The Supervisor passes no ticket of a flushed message, whose
    /// slot is -1.
    /// </summary>
    private static HirBlock OnTicket(Synthesis make, IReadOnlyList<Receiving> receives, Func<Receiving, HirBlock> held, Func<HirBlock> otherwise)
    {
        var rings = otherwise();
        foreach (var receive in receives.Where(receive => receive.Answers).Reverse())
        {
            var slot = make.Match(make.Index(make.Name(Mail + receive.Index), make.Field(make.Name(Ticket), SlotField)),
                [make.Arm(Some, Call, held(receive)), make.Arm(None, null, otherwise())]);
            var ring = make.Equal(make.Field(make.Name(Ticket), RingField), Number(make, receive.Index));
            rings = make.Block([], make.If(ring, make.Block([], slot), rings));
        }

        return rings;
    }

    /// <summary>
    /// The receive of <paramref name="receive"/>, taking its slot after its message: the slot is its home, where its
    /// frame waits when a call of it stops at an await, when it awaits.
    /// </summary>
    private static HirFn Homed(ActorDecl actor, string name, Receiving receive)
    {
        var built = receive.Built;
        var signature = built.Signature;
        var make = new Synthesis(actor.File, signature.Span.Span);
        var home = make.Parameter(Slot, SlotOf(make, name, receive));
        var parameters = new HirParameterList<HirValueParameter>(make.Span, signature.Parameters.Open, [.. signature.Parameters.Parameters, home]);
        var homed = new HirSignature(signature.Span, signature.Generics, parameters, signature.Where, signature.Row, signature.Returns);
        HirHome? waits = null;
        if (receive.Awaits)
        {
            waits = new HirHome(home, TicketField, FrameField);
        }

        return new HirFn(built.Span, built.Test, built.Name, built.Rec, homed, built.Body) { Home = waits };
    }

    /// <summary>
    /// `Mailbox&lt;A, M&gt;::room`: whether a send finds a free slot, as it always does once the actor stopped, which
    /// emptied its rings.
    /// </summary>
    private static HirFn RoomOf(Synthesis make, Receiving receive)
    {
        var free = make.Apply(Less, make.Method(make.Name(Mail + receive.Index), Pos), make.Integer(receive.Slots));
        return make.Fn(Room, [], effect: null, make.Type(Bool), make.Block([], free));
    }

    /// <summary>
    /// `Mailbox&lt;A, M&gt;::post`: the copy of a message into the first free slot of its ring, as a call to start;
    /// it answers the ticket of the slot. The Supervisor posts to no stopped actor.
    /// </summary>
    private static HirFn PostTo(Synthesis make, string name, Receiving receive)
    {
        var mail = Mail + receive.Index;
        HirStatement Write(string field, HirExpression value) => make.Write(make.Field(make.Index(make.Name(mail), make.Name(At)), field), value);
        var writes = new List<HirStatement>
        {
            make.Let(At, make.Type(Int), make.Method(make.Name(mail), Pos)),
            Write(MessageField, make.Name(Message)),
        };
        if (receive.Answers)
        {
            writes.Add(Write(EndedField, make.Bool(false)));
            writes.Add(Write(ReleasedField, make.Bool(false)));
        }

        if (receive.Frames)
        {
            writes.Add(Write(FrameField, make.Variant(FrameOf(name, receive), PointOf(0))));
        }

        if (receive.Queues)
        {
            writes.AddRange(Queued(make, receive));
        }

        var body = make.Block(writes, TicketOf(make, receive, make.Name(At)));
        return make.Fn(Post, [make.Parameter(Message, HirTypes.Type(receive.Message))], effect: null,
            make.Type(TicketRecord), body);
    }

    /// <summary>
    /// `MailTicket { ring: I, slot: slot }`, the ticket of a slot of the ring of <paramref name="receive"/>.
    /// </summary>
    private static HirRecord TicketOf(Synthesis make, Receiving receive, HirExpression slot)
    {
        var ring = Number(make, receive.Index);
        return new HirRecord(make.Span, [make.Segment(TicketRecord)],
            [new HirFieldValue(make.Span, make.Word(RingField), ring), new HirFieldValue(make.Span, make.Word(SlotField), slot)]);
    }

    /// <summary>
    /// `Answered&lt;A, M, R&gt;::take`: the answer of the call in a slot, `Some` answer, which frees the slot, or
    /// `None` when the call was flushed or its slot is empty, as every slot is once the actor stopped.
    /// </summary>
    private static HirFn TakeFrom(Synthesis make, string name, Receiving receive)
    {
        var mail = Mail + receive.Index;
        var answer = Answered(make, name, receive);
        var taken = make.Block([make.Write(make.Name(mail), Cleared(make, mail, make.Name(At)))], answer);
        var slot = make.Match(make.Index(make.Name(mail), make.Name(At)),
            [make.Arm(Some, Call, taken), make.Arm(None, null, make.Block([], make.Name(None)))]);
        var body = make.Block([], slot);
        var answers = make.Type(Option, [HirTypes.Type(receive.Returns)]);
        return make.Fn(Take, [make.Parameter(At, make.Type(Int))], effect: null, answers, body);
    }

    /// <summary>
    /// The answer of the ended call `actor.call`: `Some` of it, or `None` when the call was flushed, as its frame says.
    /// </summary>
    private static HirExpression Answered(Synthesis make, string name, Receiving receive)
    {
        var arms = FrameVariants(receive, variant => make.VariantArm(FrameOf(name, receive), variant, make.Block([], SomeAnswer(make))),
            (variant, _) => make.VariantArm(FrameOf(name, receive), variant, make.Block([], SomeAnswer(make))),
            variant => make.VariantArm(FrameOf(name, receive), variant, make.Block([], make.Name(None))));
        return make.Match(make.Field(make.Name(Call), FrameField), arms);
    }

    /// <summary>`Some(actor.call.answer)`, the answer of the ended call `actor.call`.</summary>
    private static HirCall SomeAnswer(Synthesis make) => make.Call(Some, [make.Field(make.Name(Call), AnswerField)]);

    /// <summary>
    /// The ring of <paramref name="receive"/>, `List&lt;A.slotI, N&gt;`, a slot for each call of it at once.
    /// </summary>
    private static HirNamedType Ring(Synthesis make, string name, Receiving receive) => make.Type(List, [SlotOf(make, name, receive), make.Size(receive.Slots)]);

    /// <summary>
    /// The slot of a call of <paramref name="receive"/>, `A.slotI`, which <see cref="SlotRecord"/> declares.
    /// </summary>
    private static HirNamedType SlotOf(Synthesis make, string name, Receiving receive) => make.Type(name + SlotName + receive.Index);

    /// <summary>
    /// `record A.slotI { … }`, the plex of a call of <paramref name="receive"/>: its message; the slot of the call
    /// sent after it, when the ring queues; the ticket of the slot it waits on, when the receive awaits; whether it
    /// ended and was released, when the receive answers; its frame, when the receive answers or awaits; and its answer.
    /// </summary>
    private static HirRecordDecl SlotRecord(Synthesis make, string name, Receiving receive)
    {
        var fields = new List<HirFieldDecl> { new(make.Span, make.Word(MessageField), HirTypes.Type(receive.Message)) };
        if (receive.Queues)
        {
            fields.Add(new HirFieldDecl(make.Span, make.Word(NextField), make.Type(Int)));
        }

        if (receive.Awaits)
        {
            fields.Add(new HirFieldDecl(make.Span, make.Word(TicketField), make.Type(TicketRecord)));
        }

        if (receive.Answers)
        {
            fields.Add(new HirFieldDecl(make.Span, make.Word(EndedField), make.Type(Bool)));
            fields.Add(new HirFieldDecl(make.Span, make.Word(ReleasedField), make.Type(Bool)));
        }

        // The frame follows the flags, so a frame that keeps no locals fills the padding in front of the answer.
        if (receive.Frames)
        {
            fields.Add(new HirFieldDecl(make.Span, make.Word(FrameField), make.Type(FrameOf(name, receive))));
        }

        if (receive.Answers)
        {
            fields.Add(new HirFieldDecl(make.Span, make.Word(AnswerField), HirTypes.Type(receive.Returns)));
        }

        return make.Record(name + SlotName + receive.Index, fields);
    }

    /// <summary>
    /// `data A.frameI { | await.0 | await.1 { } … | await.flushed }`, the frame of a call of
    /// <paramref name="receive"/>: no await, then a variant for each await point, which the source declares without
    /// fields, none for a receive that only answers, then a call that never goes on.
    /// </summary>
    private static HirData FrameData(Synthesis make, string name, Receiving receive)
    {
        var variants = FrameVariants(receive, variant => Variant(make, variant, fields: null),
            (variant, _) => Variant(make, variant, new HirParameterList<HirFieldDecl>(make.Span, make.Word(Open), [])),
            variant => Variant(make, variant, fields: null));
        return new HirData(make.Span, new HirTypeHead<HirTypeParameter>(make.Span, make.Word(FrameOf(name, receive)), generics: null), variants);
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
    /// The match on the frame of the slot the turn is at, a block for each variant of it: <paramref name="unstarted"/>,
    /// <paramref name="paused"/> at an await point, which it takes, and <paramref name="flushed"/>.
    /// </summary>
    private static HirMatchStatement FrameMatch(Synthesis make, string name, Receiving receive, HirBlock unstarted, Func<int, HirBlock> paused, HirBlock flushed)
    {
        var arms = FrameVariants(receive, variant => make.VariantArm(FrameOf(name, receive), variant, unstarted),
            (variant, point) => make.VariantArm(FrameOf(name, receive), variant, paused(point)),
            variant => make.VariantArm(FrameOf(name, receive), variant, flushed));
        return new HirMatchStatement(make.Match(make.Field(make.Name(Slot), FrameField), arms), ends: false);
    }

    private static HirVariant Variant(Synthesis make, string name, HirParameterList<HirFieldDecl>? fields) =>
        new(make.Span, new HirTypeHead<HirVariantParameter>(make.Span, make.Word(name), generics: null), fields);

    /// <summary>The name of the data type the frame of <paramref name="receive"/> is: `Counter.frame0`.</summary>
    private static string FrameOf(string name, Receiving receive) => name + Frame + receive.Index;

    /// <summary>The variant of a frame for await point <paramref name="point"/>, 0 for none: `await.1`.</summary>
    private static string PointOf(int point) => Point + Digits(point);

    /// <summary>The integer literal <paramref name="number"/>, a ring's index.</summary>
    private static HirInteger Number(Synthesis make, int number) => make.Integer(Digits(number));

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
                "Write the message's type and how many messages its ring holds at once; without slots it holds one.", ErrorCodes.ReceiveTakes);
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
            sink.Report(fn.Id, $"`{actor.Name.Text}` declares two receives of `{written}`, and each message type has one receive and one ring",
                "Keep one receive of it, and write all it does there.", ErrorCodes.ActorDeclaresTwice);
            return;
        }

        var (built, awaited) = function(fn);
        receives.Add(new Receiving(fn, message, slots, receives.Count, built, awaited));
    }

    /// <summary>A type as it is written, its spacing set aside, so two writings of one type compare alike.</summary>
    private static string Written(TypeRef type) => HirPrinter.Written(HirTypes.Type(type));

    /// <summary>
    /// Refuses <paramref name="fn"/>, a function of <paramref name="actor"/> that is no `start` and no `receive`.
    /// </summary>
    private void Refuse(ActorDecl actor, FnDecl fn) =>
        sink.Report(fn.Id, $"`{actor.Name.Text}` declares `{fn.Name.Text}`, but an actor's functions are its `start` and its `receive`s",
            "Write the work in `start` or in a `receive<M, N>`, or in a function of the module, which they call.", ErrorCodes.ActorFunction);
}
