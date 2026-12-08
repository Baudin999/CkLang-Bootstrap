using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// What an `actor` is in the core language, as Actors.ck declares its traits:
/// <code>
/// actor Counter {
///   let mut seen: Int = 0;
///   fn start() effect Supervisor -> Unit { … }
///   fn receive&lt;Tick, 8&gt;(tick: Tick) effect Supervisor -> Unit { … }
/// }
/// </code>
/// is the record `Counter` of its state: `seen` and, apart from any name a program writes, `actor.stopped` and one ring
/// `actor.mail0: List&lt;Counter.slot0, 8&gt;` for each receive, its N slots each holding one call of it, a
/// `MailSlot&lt;Tick, Unit, Counter.frame0&gt;`: the message, whether a call awaits its answer, whether it ended, its answer, its await point and its frame,
/// the record `Counter.frame0` the source declares without fields, whose fields are the locals the receive keeps across
/// an await, which the compiler lays out once it knows them. The program holds the state once, as one object; and these
/// impls, each of whose methods reads and writes that state by its bare names:
/// <code>
/// impl Actor&lt;Counter&gt; {
///   fn start() … { … }                                         // the actor's own, or one that does nothing
///   fn stop() effect Supervisor -> Unit = Supervisor::stop&lt;Counter&gt;()
///   fn halt() -> Unit { mut actor.stopped with true; mut actor.mail0 with []; }
///   fn serve() -> Bool {
///     let mut actor.freed0: List&lt;Int, 8&gt; = [];
///     mut for (actor.slot, actor.at) in actor.mail0 {
///       if actor.stopped { } else { if actor.slot.ended { } else {
///         let actor.answer: Unit = Receive&lt;Counter, Tick, Unit, Counter.slot0, 8&gt;::receive(actor.slot.message, actor.slot);
///         if actor.stopped { } else { if actor.slot.point &gt; 0 { } else {
///           mut actor.slot.ended with true;
///           if actor.slot.awaited { mut actor.slot.answer with actor.answer; } else { mut actor.freed0[actor.freed0.pos()] with actor.at; }
///         } }
///       } }
///     }
///     for actor.at in actor.freed0 { mut actor.mail0 with actor.mail0.clear(actor.at); }
///     if actor.stopped { false } else { true }
///   }
/// }
/// impl Receive&lt;Counter, Tick, Unit, Counter.slot0, 8&gt; { fn receive(tick: Tick, actor.slot: Counter.slot0) … { … } }
/// impl Mailbox&lt;Counter, Tick&gt; {
///   fn room() -> Bool = if actor.stopped { true } else { actor.mail0.pos() &lt; 8 }
///   fn post(actor.message: Tick, actor.awaited: Bool) -> Int {
///     if actor.stopped { -1 } else {
///       let actor.at: Int = actor.mail0.pos();
///       mut actor.mail0[actor.at].message with actor.message; … awaited, ended with false, point with 0 …
///       actor.at
///     }
///   }
///   fn waits(actor.at: Int) -> Bool =
///     if actor.stopped { false } else { match actor.mail0[actor.at] { | Some(actor.call) => if actor.call.ended { false } else { true } | None => false } }
/// }
/// impl Answered&lt;Counter, Tick, Unit&gt; {
///   fn take(actor.at: Int) -> List&lt;Unit, 1&gt; =
///     if actor.stopped { [] } else { match actor.mail0[actor.at] {
///       | Some(actor.call) => { mut actor.mail0 with actor.mail0.clear(actor.at); if actor.call.point == 0 { [actor.call.answer] } else { [] } }
///       | None => [] } }
/// }
/// </code>
/// A send is the copy of the message into the first free slot of its ring, and a turn of `serve` runs the call of each
/// slot filled when it starts, in slot order, until the actor stops: a call that stops at an await keeps its slot, its
/// frame waiting there, and runs on from its await point on a later turn; a call that ended frees its slot, unless a call
/// awaits its answer, which takes it and frees the slot. A halted actor's rings are flushed, and a message sent to it
/// is dropped. The receive's slot is its home, where its frame waits: nothing after the HIR knows an actor.
/// </summary>
public sealed class ActorDesugaring(ErrorSink sink, Func<FnDecl, HirFn> function, Func<LetStatement, HirStateField> written)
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

    public const string Start = "start";
    public const string Stop = "stop";
    public const string Halt = "halt";
    public const string Serve = "serve";
    public const string Receive = "receive";
    public const string Room = "room";
    public const string Post = "post";
    public const string Waits = "waits";
    public const string Take = "take";

    /// <summary>The record of a slot, as Actors.ck declares it, and its fields.</summary>
    private const string SlotRecord = "MailSlot";
    private const string MessageField = "message";
    private const string AwaitedField = "awaited";
    private const string EndedField = "ended";
    private const string AnswerField = "answer";
    public const string PointField = "point";
    public const string FrameField = "frame";

    private const string Stopped = "actor.stopped";
    private const string Mut = "mut";
    private const string Mail = "actor.mail";
    private const string Freed = "actor.freed";
    private const string Served = "actor.served";
    private const string Slot = "actor.slot";
    private const string At = "actor.at";
    private const string Call = "actor.call";
    private const string Message = "actor.message";
    private const string Awaited = "actor.awaited";
    private const string Answer = "actor.answer";
    private const string Frame = ".frame";
    private const string SlotName = ".slot";
    private const string Some = "Some";
    private const string None = "None";
    private const string Bool = LanguageNames.Bool;
    private const string Int = LanguageNames.Int;
    private const string Unit = LanguageNames.Unit;
    private const string List = ListType.ListName;
    private const string Pos = "pos";
    private const string Clear = "clear";
    private const string Less = "<";
    private const string Greater = ">";
    private const string Zero = "0";
    private const string One = "1";
    private const string OneSlot = "1";

    /// <summary>A receive of an actor as the desugaring reads it: its function, its message's type and its slots, as `receive&lt;Tick, 8&gt;` writes them.</summary>
    private sealed record Receiving(FnDecl Function, TypeRef Message, Token Slots, int Index)
    {
        /// <summary>The type it answers, as its signature writes it.</summary>
        public TypeRef Returns => Function.Signature.Returns;
    }

    /// <summary>
    /// The items <paramref name="actor"/> is: its type, its state, the frame record of each receive and its impls. A
    /// function other than `start` and `receive`, and a receive that does not write its message's type, are refused
    /// into the sink and left out.
    /// </summary>
    public IReadOnlyList<HirItem> Items(ActorDecl actor)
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
        foreach (var receive in receives)
        {
            fields.Add(new HirStateField(make.Span, make.Word(Mut), make.Word(Mail + receive.Index), Ring(make, name, receive), new HirList(make.Span, []),
                StateFieldRole.Ring));
        }

        var state = make.State(Spans.Written(actor.File, actor.Name.Span), actor.Name, fields);
        List<HirItem> items = [state.Record, state, Lifecycle(make, name, start, receives, state)];
        foreach (var receive in receives)
        {
            items.Add(make.Record(FrameOf(name, receive), []));
            items.Add(Slotted(make, name, receive));
            items.Add(make.Impl(make.Type(ReceiveTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns),
                SlotOf(make, name, receive), make.Size(receive.Slots)]), [Homed(actor, name, receive)], state));
            items.Add(make.Impl(make.Type(MailboxTrait, [make.Type(name), HirTypes.Type(receive.Message)]),
                [RoomOf(make, receive), PostTo(make, receive), WaitsOn(make, receive)], state));
            items.Add(make.Impl(make.Type(AnsweredTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns)]),
                [TakeFrom(make, receive)], state));
        }

        return items;
    }

    /// <summary>
    /// The roster the config lists, `impl Roster&lt;Listed&gt;`, made in <paramref name="make"/>: its `start` starts each
    /// of <paramref name="listed"/> in order, and its `serve`, one round, serves each once, in order, and answers whether
    /// any still runs.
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

    /// <summary>`impl Actor&lt;A&gt;`: the actor's start, or one that does nothing, its stop, its halt and its turn.</summary>
    private HirImpl Lifecycle(Synthesis make, string name, FnDecl? start, IReadOnlyList<Receiving> receives, HirState state)
    {
        var started = start is null ? make.Fn(Start, [], effect: null, make.Type(Unit), make.Block([])) : function(start);
        var stop = make.Fn(Stop, [], SupervisorEffect, make.Type(Unit),
            make.Block([], make.Call(make.Segment(SupervisorEffect), make.Segment(Stop, [make.Type(name)]), [])));

        var halts = new List<HirStatement> { make.Write(make.Name(Stopped), make.Bool(true)) };
        var serves = new List<HirStatement>();
        foreach (var receive in receives)
        {
            halts.Add(make.Write(make.Name(Mail + receive.Index), new HirList(make.Span, [])));
            serves.AddRange(Turn(make, name, receive));
        }

        var halt = make.Fn(Halt, [], effect: null, make.Type(Unit), make.Block(halts));
        var runs = make.If(make.Name(Stopped), make.Block([], make.Bool(false)), make.Block([], make.Bool(true)));
        var serve = make.Fn(Serve, [], effect: null, make.Type(Bool), make.Block(serves, runs));
        return make.Impl(make.Type(ActorTrait, [make.Type(name)]), [started, stop, halt, serve], state);
    }

    /// <summary>
    /// One turn of the ring of <paramref name="receive"/>: the call of each slot filled when the turn starts that has
    /// not ended runs, or runs on from where it stopped, while the actor runs; a call that ended keeps its slot for the
    /// call that awaits its answer, or frees it once the turn is done.
    /// </summary>
    private static IReadOnlyList<HirStatement> Turn(Synthesis make, string name, Receiving receive)
    {
        var mail = Mail + receive.Index;
        var freed = Freed + receive.Index;
        var slot = make.Name(Slot);
        var call = make.Call(make.Segment(ReceiveTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns),
            SlotOf(make, name, receive), make.Size(receive.Slots)]), make.Segment(Receive), [make.Field(slot, MessageField), make.Name(Slot)]);
        var free = make.Write(make.Index(make.Name(freed), make.Method(make.Name(freed), Pos)), make.Name(At));
        var answered = make.Write(make.Field(make.Name(Slot), AnswerField), make.Name(Answer));
        var ended = make.Block([
            make.Write(make.Field(make.Name(Slot), EndedField), make.Bool(true)),
            make.When(make.Field(make.Name(Slot), AwaitedField), make.Block([answered]), make.Block([free])),
        ]);
        var paused = make.Apply(Greater, make.Field(make.Name(Slot), PointField), make.Integer(Zero));
        var after = make.When(make.Name(Stopped), make.Block([]), make.Block([make.When(paused, make.Block([]), ended)]));
        var runs = make.Block([make.Let(Answer, HirTypes.Type(receive.Returns), call), after]);
        var due = make.When(make.Field(make.Name(Slot), EndedField), make.Block([]), runs);
        var body = make.Block([make.When(make.Name(Stopped), make.Block([]), make.Block([due]))]);
        var clear = make.Write(make.Name(mail), Cleared(make, mail));
        return [
            make.MutLet(freed, make.Type(List, [make.Type(Int), make.Size(receive.Slots)]), new HirList(make.Span, [])),
            make.MutFor(Slot, At, make.Name(mail), body),
            make.For(At, make.Name(freed), make.Block([clear])),
        ];
    }

    /// <summary>`actor.mailN.clear(actor.at)`, the ring with the slot `actor.at` names freed.</summary>
    private static HirCall Cleared(Synthesis make, string mail) => new(make.Span, make.Field(make.Name(mail), Clear), [make.Name(At)]);

    /// <summary>
    /// The receive of <paramref name="receive"/>, taking its slot after its message: the slot is its home, where its
    /// frame waits when a call of it stops at an await.
    /// </summary>
    private HirFn Homed(ActorDecl actor, string name, Receiving receive)
    {
        var built = function(receive.Function);
        var signature = built.Signature;
        var make = new Synthesis(actor.File, signature.Span.Span);
        var home = make.Parameter(Slot, SlotOf(make, name, receive));
        var parameters = new HirParameterList<HirValueParameter>(make.Span, signature.Parameters.Open, [.. signature.Parameters.Parameters, home]);
        var homed = new HirSignature(signature.Span, signature.Generics, parameters, signature.Where, signature.Row, signature.Returns);
        return new HirFn(built.Span, built.Test, built.Name, built.Rec, homed, built.Body) { Home = new HirHome(home, PointField, FrameField) };
    }

    /// <summary>`Mailbox&lt;A, M&gt;::room`: whether a send finds a free slot, as it always does once the actor stopped, which flushes it.</summary>
    private static HirFn RoomOf(Synthesis make, Receiving receive)
    {
        var free = make.Apply(Less, make.Method(make.Name(Mail + receive.Index), Pos), make.Integer(receive.Slots));
        var body = make.Block([], make.If(make.Name(Stopped), make.Block([], make.Bool(true)), make.Block([], free)));
        return make.Fn(Room, [], effect: null, make.Type(Bool), body);
    }

    /// <summary>
    /// `Mailbox&lt;A, M&gt;::post`: the copy of a message into the first free slot of its ring, as a call to start, which a
    /// call awaits or not; it answers the slot, or -1 once the actor stopped, which flushes the message.
    /// </summary>
    private static HirFn PostTo(Synthesis make, Receiving receive)
    {
        var mail = Mail + receive.Index;
        HirStatement Write(string field, HirExpression value) => make.Write(make.Field(make.Index(make.Name(mail), make.Name(At)), field), value);
        var writes = new List<HirStatement>
        {
            make.Let(At, make.Type(Int), make.Method(make.Name(mail), Pos)),
            Write(MessageField, make.Name(Message)),
            Write(AwaitedField, make.Name(Awaited)),
            Write(EndedField, make.Bool(false)),
            Write(PointField, make.Integer(Zero)),
        };
        var body = make.Block([], make.If(make.Name(Stopped), make.Block([], make.Integer(One, negative: true)), make.Block(writes, make.Name(At))));
        return make.Fn(Post, [make.Parameter(Message, HirTypes.Type(receive.Message)), make.Parameter(Awaited, make.Type(Bool))], effect: null,
            make.Type(Int), body);
    }

    /// <summary>`Mailbox&lt;A, M&gt;::waits`: whether the call in a slot is still to end, as none is once the actor stopped.</summary>
    private static HirFn WaitsOn(Synthesis make, Receiving receive)
    {
        var running = make.If(make.Field(make.Name(Call), EndedField), make.Block([], make.Bool(false)), make.Block([], make.Bool(true)));
        var slot = make.Match(make.Index(make.Name(Mail + receive.Index), make.Name(At)),
            [make.Arm(Some, Call, make.Block([], running)), make.Arm(None, null, make.Block([], make.Bool(false)))]);
        var body = make.Block([], make.If(make.Name(Stopped), make.Block([], make.Bool(false)), make.Block([], slot)));
        return make.Fn(Waits, [make.Parameter(At, make.Type(Int))], effect: null, make.Type(Bool), body);
    }

    /// <summary>
    /// `Answered&lt;A, M, R&gt;::take`: the answer of the call in a slot, a list of one, which frees the slot, or an empty
    /// list when the call was flushed, as every call is once the actor stopped.
    /// </summary>
    private static HirFn TakeFrom(Synthesis make, Receiving receive)
    {
        var mail = Mail + receive.Index;
        var answer = make.If(make.Equal(make.Field(make.Name(Call), PointField), make.Integer(Zero)),
            make.Block([], new HirList(make.Span, [make.Field(make.Name(Call), AnswerField)])), make.Block([], new HirList(make.Span, [])));
        var taken = make.Block([make.Write(make.Name(mail), Cleared(make, mail))], answer);
        var slot = make.Match(make.Index(make.Name(mail), make.Name(At)),
            [make.Arm(Some, Call, taken), make.Arm(None, null, make.Block([], new HirList(make.Span, [])))]);
        var body = make.Block([], make.If(make.Name(Stopped), make.Block([], new HirList(make.Span, [])), make.Block([], slot)));
        var answers = make.Type(List, [HirTypes.Type(receive.Returns), make.Size(OneSlot)]);
        return make.Fn(Take, [make.Parameter(At, make.Type(Int))], effect: null, answers, body);
    }

    /// <summary>The ring of <paramref name="receive"/>, `List&lt;MailSlot&lt;M, R, A.frameI&gt;, N&gt;`, a slot for each call of it at once.</summary>
    private static HirNamedType Ring(Synthesis make, string name, Receiving receive) => make.Type(List, [SlotOf(make, name, receive), make.Size(receive.Slots)]);

    /// <summary>The slot of a call of <paramref name="receive"/>, `A.slotI`, which <see cref="Slotted"/> declares.</summary>
    private static HirNamedType SlotOf(Synthesis make, string name, Receiving receive) => make.Type(name + SlotName + receive.Index);

    /// <summary>`type A.slotI = MailSlot&lt;M, R, A.frameI&gt;`, the slot of a call of <paramref name="receive"/>.</summary>
    private static HirAlias Slotted(Synthesis make, string name, Receiving receive)
    {
        var slot = make.Type(SlotRecord, [HirTypes.Type(receive.Message), HirTypes.Type(receive.Returns), make.Type(FrameOf(name, receive))]);
        return new HirAlias(make.Span, new HirTypeHead<HirTypeParameter>(make.Span, make.Word(name + SlotName + receive.Index), generics: null), slot);
    }

    /// <summary>The name of the record the frame of <paramref name="receive"/> is: `Counter.frame0`.</summary>
    private static string FrameOf(string name, Receiving receive) => name + Frame + receive.Index;

    /// <summary>
    /// The start of <paramref name="actor"/> once <paramref name="fn"/>, a `start`, is read after <paramref name="start"/>,
    /// the one read before it or null: <paramref name="fn"/>, unless it writes `&lt;…&gt;`, which a start takes no message
    /// for, or a start came before it; each refused into the sink and left out.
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
    /// Adds the receive <paramref name="fn"/> of <paramref name="actor"/> declares to <paramref name="receives"/> when it
    /// writes its message's type and, when it writes them, its slots, `receive&lt;Tick, 8&gt;`, one slot when it writes
    /// none, and takes one parameter written with that type. Refused into the sink and left out when it writes anything
    /// else, or when a receive before it names the message type as it is written.
    /// </summary>
    private void Received(ActorDecl actor, FnDecl fn, List<Receiving> receives)
    {
        var takes = fn.Signature.Takes?.Arguments ?? [];
        TypeRef message;
        Token slots;
        if (takes is [{ Type: { } bare }])
        {
            message = bare;
            slots = new Token(TokenKind.Integer, string.Empty, fn.Name.Span.Start, OneSlot, fn.Name.Span);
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

        receives.Add(new Receiving(fn, message, slots, receives.Count));
    }

    /// <summary>A type as it is written, its spacing set aside, so two writings of one type compare alike.</summary>
    private static string Written(TypeRef type) => HirPrinter.Written(HirTypes.Type(type));

    /// <summary>Refuses <paramref name="fn"/>, a function of <paramref name="actor"/> that is no `start` and no `receive`.</summary>
    private void Refuse(ActorDecl actor, FnDecl fn) =>
        sink.Report(fn.Id, $"`{actor.Name.Text}` declares `{fn.Name.Text}`, but an actor's functions are its `start` and its `receive`s",
            "Write the work in `start` or in a `receive<M, N>`, or in a function of the module, which they call.", ErrorCodes.ActorFunction);
}
