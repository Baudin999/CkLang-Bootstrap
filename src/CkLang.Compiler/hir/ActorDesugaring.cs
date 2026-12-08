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
/// is the type `newtype Counter = Unit`, which holds nothing; its state, `seen` and, apart from any name a program writes,
/// `actor.stopped` and one ring `actor.mail0: List&lt;Tick, 8&gt;` for each receive, its N slots each holding one
/// message; and these impls, each of whose methods reads and writes that state by its bare names:
/// <code>
/// impl Actor&lt;Counter&gt; {
///   fn start() … { … }                                         // the actor's own, or one that does nothing
///   fn stop() effect Supervisor -> Unit = Supervisor::stop&lt;Counter&gt;()
///   fn halt() -> Unit { mut actor.stopped with true; mut actor.mail0 with []; }
///   fn serve() -> Bool {
///     let actor.taken0: List&lt;Tick, 8&gt; = actor.mail0;
///     mut actor.mail0 with [];
///     for actor.message in actor.taken0 { if actor.stopped { } else { Receive&lt;Counter, Tick, Unit, 8&gt;::receive(actor.message); } }
///     if actor.stopped { false } else { true }
///   }
/// }
/// impl Receive&lt;Counter, Tick, Unit, 8&gt; { fn receive(tick: Tick) … { … } }
/// impl Mailbox&lt;Counter, Tick&gt; {
///   fn post(message: Tick) -> Bool {
///     if actor.stopped { true } else { if actor.mail0.pos() == 8 { false } else { mut actor.mail0[actor.mail0.pos()] with message; true } }
///   }
/// }
/// </code>
/// A send is the copy of the message into the first empty slot of its ring, and a turn of `serve` takes every message
/// the rings hold, empties them, and runs the receive of each in the order they were sent, until the actor stops: a
/// halted actor's rings are flushed, and a message sent to it is dropped. A receive's answer goes nowhere yet: no call
/// awaits it. Nothing after the HIR knows an actor.
/// </summary>
public sealed class ActorDesugaring(ErrorSink sink, Func<FnDecl, HirFn> function, Func<Expression, HirExpression> expression)
{
    public const string ActorTrait = "Actor";
    public const string ReceiveTrait = "Receive";
    public const string MailboxTrait = "Mailbox";
    public const string RosterTrait = "Roster";
    public const string ListedType = "Listed";
    public const string ActorsModule = "Actors";
    public const string SupervisorEffect = "Supervisor";
    public const string SendOperation = "SendMessage";
    public const string StopOperation = "stop";

    public const string Start = "start";
    public const string Stop = "stop";
    public const string Halt = "halt";
    public const string Serve = "serve";
    public const string Receive = "receive";
    public const string Post = "post";

    /// <summary>The name the memory report gives the field the Supervisor marks an actor stopped in.</summary>
    public const string StoppedShown = "stopped";

    private const string Stopped = "actor.stopped";
    private const string Mail = "actor.mail";
    private const string Taken = "actor.taken";
    private const string Served = "actor.served";
    private const string Message = "actor.message";
    private const string Answer = "actor.answer";
    private const string Bool = LanguageNames.Bool;
    private const string Unit = LanguageNames.Unit;
    private const string List = ListType.ListName;
    private const string Pos = "pos";
    private const string OneSlot = "1";

    /// <summary>A receive of an actor as the desugaring reads it: its function, its message's type and its slots, as `receive&lt;Tick, 8&gt;` writes them.</summary>
    private sealed record Receiving(FnDecl Function, TypeRef Message, Token Slots, int Index);

    /// <summary>
    /// The items <paramref name="actor"/> is: its type, its state and its impls. A function other than `start` and
    /// `receive`, and a receive that does not write its message's type, are refused into the sink and left out.
    /// </summary>
    public IReadOnlyList<HirItem> Items(ActorDecl actor)
    {
        var make = new Synthesis(actor.File, actor.Span);
        var name = actor.Name.Text;
        var receives = new List<Receiving>();
        FnDecl? start = null;
        foreach (var fn in actor.Functions)
        {
            if (fn.Name.Is(Start) && fn.Signature.Takes is null)
            {
                start = fn;
            }
            else if (fn.Name.Is(Receive))
            {
                Received(fn, receives);
            }
            else
            {
                Refuse(actor, fn);
            }
        }

        var fields = new List<HirStateField>();
        foreach (var field in actor.Fields)
        {
            fields.Add(new HirStateField(Spans.Of(field), field.Mut, field.Name, HirTypes.Type(field.Type), expression(field.Value)));
        }

        fields.Add(new HirStateField(make.Span, make.Word("mut"), make.Word(Stopped), make.Type(Bool), make.Bool(false)));
        foreach (var receive in receives)
        {
            fields.Add(new HirStateField(make.Span, make.Word("mut"), make.Word(Mail + receive.Index), Ring(make, receive), new HirList(make.Span, [])));
        }

        var state = new HirState(make.Span, actor.Name, fields);
        var newtype = new HirDistinct(make.Span, new HirTypeHead<HirTypeParameter>(Spans.Written(actor.File, actor.Name.Span), actor.Name, generics: null),
            make.Type(Unit));
        List<HirItem> items = [newtype, state, Lifecycle(make, name, start, receives, state)];
        foreach (var receive in receives)
        {
            items.Add(make.Impl(make.Type(ReceiveTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Function.Signature.Returns),
                make.Size(receive.Slots)]), [function(receive.Function)], state));
            items.Add(make.Impl(make.Type(MailboxTrait, [make.Type(name), HirTypes.Type(receive.Message)]), [PostTo(make, receive)], state));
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
            make.Block([], make.Call(make.Segment(SupervisorEffect), make.Segment(StopOperation, [make.Type(name)]), [])));

        var halts = new List<HirStatement> { make.Write(make.Name(Stopped), make.Bool(true)) };
        var serves = new List<HirStatement>();
        foreach (var receive in receives)
        {
            var mail = Mail + receive.Index;
            var taken = Taken + receive.Index;
            halts.Add(make.Write(make.Name(mail), new HirList(make.Span, [])));
            serves.Add(make.Let(taken, Ring(make, receive), make.Name(mail)));
            serves.Add(make.Write(make.Name(mail), new HirList(make.Span, [])));
            var run = make.Block([Run(make, name, receive)]);
            serves.Add(make.For(Message, make.Name(taken), make.Block([make.When(make.Name(Stopped), make.Block([]), run)])));
        }

        var halt = make.Fn(Halt, [], effect: null, make.Type(Unit), make.Block(halts));
        var runs = make.If(make.Name(Stopped), make.Block([], make.Bool(false)), make.Block([], make.Bool(true)));
        var serve = make.Fn(Serve, [], effect: null, make.Type(Bool), make.Block(serves, runs));
        return make.Impl(make.Type(ActorTrait, [make.Type(name)]), [started, stop, halt, serve], state);
    }

    /// <summary>
    /// The receive of one message, `Receive&lt;A, M, R, N&gt;::receive(actor.message)`, as a statement: its answer,
    /// when it has one, is bound and goes nowhere.
    /// </summary>
    private static HirStatement Run(Synthesis make, string name, Receiving receive)
    {
        var call = make.Call(make.Segment(ReceiveTrait, [make.Type(name), HirTypes.Type(receive.Message), HirTypes.Type(receive.Function.Signature.Returns),
            make.Size(receive.Slots)]), make.Segment(Receive), [make.Name(Message)]);
        if (receive.Function.Signature.Returns is NamedTypeRef { Name.Text: Unit, Arguments: null, Module: null })
        {
            return make.Statement(call);
        }

        return make.Let(Answer, HirTypes.Type(receive.Function.Signature.Returns), call);
    }

    /// <summary>Whether <paramref name="field"/>, a field of an actor's state, is one of its rings, one per receive.</summary>
    public static bool IsRing(HirStateField field) => field.Name.Text.StartsWith(Mail, StringComparison.Ordinal);

    /// <summary>
    /// The name a reader knows <paramref name="field"/>, a field of an actor's state that is no ring, by: the one the
    /// source writes, or `stopped` for the one the desugaring adds.
    /// </summary>
    public static string Shown(HirStateField field)
    {
        if (field.Name.Text == Stopped)
        {
            return StoppedShown;
        }

        return field.Name.Text;
    }

    /// <summary>`Mailbox&lt;A, M&gt;::post`: the copy of a message into the first empty slot of its ring, true unless the ring is full.</summary>
    private static HirFn PostTo(Synthesis make, Receiving receive)
    {
        var mail = Mail + receive.Index;
        var copy = make.Write(new HirIndex(make.Span, make.Name(mail), make.Method(make.Name(mail), Pos)), make.Name(Message));
        var room = make.If(make.Equal(make.Method(make.Name(mail), Pos), make.Integer(receive.Slots)), make.Block([], make.Bool(false)),
            make.Block([copy], make.Bool(true)));
        var body = make.Block([], make.If(make.Name(Stopped), make.Block([], make.Bool(true)), make.Block([], room)));
        return make.Fn(Post, [make.Parameter(Message, HirTypes.Type(receive.Message))], effect: null, make.Type(Bool), body);
    }

    /// <summary>The ring of <paramref name="receive"/>, `List&lt;M, N&gt;`, a slot for each message it holds at once.</summary>
    private static HirNamedType Ring(Synthesis make, Receiving receive) => make.Type(List, [HirTypes.Type(receive.Message), make.Size(receive.Slots)]);

    /// <summary>
    /// Adds the receive <paramref name="fn"/> declares to <paramref name="receives"/>, its actor's, when it writes its
    /// message's type and, when it writes them, its slots, `receive&lt;Tick, 8&gt;`; one slot when it writes none.
    /// Refused into the sink and left out when it writes anything else.
    /// </summary>
    private void Received(FnDecl fn, List<Receiving> receives)
    {
        var takes = fn.Signature.Takes?.Arguments ?? [];
        if (takes is [{ Type: { } message }])
        {
            receives.Add(new Receiving(fn, message, new Token(TokenKind.Integer, string.Empty, fn.Name.Span.Start, OneSlot, fn.Name.Span), receives.Count));
            return;
        }

        if (takes is [{ Type: { } typed }, { Value: SizeRef slots }])
        {
            receives.Add(new Receiving(fn, typed, slots.Integer, receives.Count));
            return;
        }

        sink.Report(fn.Id, "a receive writes the type of the message it takes and its slots, as `receive<Tick, 8>`",
            "Write the message's type and how many messages its ring holds at once; without slots it holds one.", ErrorCodes.ReceiveTakes);
    }

    /// <summary>Refuses <paramref name="fn"/>, a function of <paramref name="actor"/> that is no `start` and no `receive`.</summary>
    private void Refuse(ActorDecl actor, FnDecl fn)
    {
        if (fn.Name.Is(Start))
        {
            sink.Report(fn.Id, "an actor's `start` takes no message, so it writes no `<…>`",
                "Write `fn start() -> Unit`; a `receive<M, N>` takes a message.", ErrorCodes.ReceiveTakes);
            return;
        }

        sink.Report(fn.Id, $"`{actor.Name.Text}` declares `{fn.Name.Text}`, but an actor's functions are its `start` and its `receive`s",
            "Write the work in `start` or in a `receive<M, N>`, or in a function of the module, which they call.", ErrorCodes.ActorFunction);
    }
}
