using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The function being built: hands out its locals and blocks, and seals each block with its terminator. Block 0 is the
/// entry, open from the start; a block is opened when the builder starts it and closed when it seals it. Every local
/// takes the id <paramref name="types"/> gives its type. Every local, statement, terminator and block takes the source
/// id of the node the translation works on as it is made, the one <paramref name="sink"/> marks as worked on. The
/// function takes <paramref name="source"/>, its declaration.
/// </summary>
public sealed class MirFunctionBuilder(TypeTableBuilder types, ErrorSink sink, SourceId source)
{
    private readonly List<MirLocalDeclaration> _locals = [];
    private readonly List<MirBlock?> _blocks = [null];
    private readonly List<MirStatement> _open = [];
    private readonly SourceId _declared = source;
    private MirBlockId _current = new(0);
    private SourceId _started = source;
    private SourceId? _arm;
    private bool _ended;

    /// <summary>The node the translation works on, which each node the builder makes takes as its source.</summary>
    private SourceId At => sink.Working ?? throw new InvalidOperationException("the MIR builder makes a node where no node of the source is worked on");

    /// <summary>A local of <paramref name="type"/>, named <paramref name="name"/> or a temporary when null.</summary>
    public MirLocal NewLocal(LocalName? name, CkType type) => NewLocal(name, types.Of(type), type.ToString());

    /// <summary>A word local that holds an address, named <paramref name="name"/> or a temporary when null.</summary>
    public MirLocal NewAddress(LocalName? name) => NewLocal(name, types.Address, ConcreteAddress.Printed);

    /// <summary>A temporary that holds a function value, of the closure type <paramref name="closure"/>.</summary>
    public MirLocal NewClosure(TypeId closure) => NewLocal(null, closure, ConcreteClosure.Printed);

    /// <summary>A temporary of the type of <paramref name="local"/>, written as it is.</summary>
    public MirLocal NewLike(MirLocal local) => NewLocal(null, _locals[local.Index].Type, _locals[local.Index].Written);

    /// <summary>The type of the value <paramref name="operand"/> reads: its local's, its constant's own, or its place's.</summary>
    public TypeId IdOf(MirOperand operand) => operand.Accept(new MirOperandType(_locals));

    /// <summary>
    /// A temporary of <paramref name="type"/> that holds a value of no work of its own, as a parameter's home does: it
    /// is lowered from the node worked on.
    /// </summary>
    public MirLocal NewLowered(CkType type) => Declare(null, types.Of(type), type.ToString(), lowered: true);

    /// <summary>
    /// A named local takes the place of its name as its source, and a temporary the node worked on. A temporary made
    /// where no node inside the function is worked on holds the value of no work: it is lowered from the declaration.
    /// </summary>
    private MirLocal NewLocal(LocalName? name, TypeId type, string written) =>
        Declare(name, type, written, lowered: name is null && At == _declared);

    private MirLocal Declare(LocalName? name, TypeId type, string written, bool lowered)
    {
        var source = name?.Declared ?? At;
        _locals.Add(new MirLocalDeclaration(type, name?.Text, written, source, name?.WrittenAt ?? source, lowered));
        return new MirLocal(_locals.Count - 1);
    }

    /// <summary>A block to start later, once a terminator names it.</summary>
    public MirBlockId NewBlock()
    {
        _blocks.Add(null);
        return new MirBlockId(_blocks.Count - 1);
    }

    public void Emit(MirStatement statement)
    {
        RequireOpen();
        _open.Add(statement with { Source = At });
    }

    /// <summary>Ends the open block with <paramref name="terminator"/>.</summary>
    public void Seal(MirTerminator terminator)
    {
        RequireOpen();
        _blocks[_current.Index] = new MirBlock([.. _open], terminator with { Source = At }, _started) { Arm = _arm };
        _open.Clear();
        _ended = true;
    }

    /// <summary>Opens <paramref name="block"/>, a block made and not yet built.</summary>
    public void Start(MirBlockId block)
    {
        _current = block;
        _started = At;
        _arm = null;
        _ended = false;
    }

    /// <summary>
    /// Marks the open block as the start of <paramref name="arm"/>, the `then` or the `else` block of a written `if` or
    /// an arm of a `match`. Only a block that holds nothing yet starts one.
    /// </summary>
    public void Arm(SourceId arm)
    {
        RequireOpen();
        if (_open.Count > 0)
        {
            throw new InvalidOperationException("compiler bug: the MIR builder marks a block that already holds a statement as the start of an arm");
        }

        _arm = arm;
    }

    /// <summary>
    /// Each of <paramref name="tested"/> in order: its <paramref name="test"/>, which ends the open block with a jump to
    /// the first block it is handed when the test holds and to the second when it fails, then its <paramref name="body"/>
    /// when the test holds or the next test when it fails; <paramref name="last"/> runs untested where every test failed.
    /// Every body that does not end its block with a terminator of its own goes on to one join, where the builder goes
    /// on. When every body ends its own, no join is made and no block is open after the chain.
    /// </summary>
    public void Chain<T>(IEnumerable<T> tested, Action<T, MirBlockId, MirBlockId> test, Action<T> body, Action last)
    {
        MirBlockId? join = null;
        foreach (var each in tested)
        {
            var then = NewBlock();
            var next = NewBlock();
            test(each, then, next);
            Start(then);
            body(each);
            join = Join(join);
            Start(next);
        }

        last();
        join = Join(join);
        if (join is { } joined)
        {
            Start(joined);
        }
    }

    /// <summary>The open block ended with a jump to <paramref name="join"/>, made now if none was, unless a terminator of its own ended it.</summary>
    private MirBlockId? Join(MirBlockId? join)
    {
        if (_ended)
        {
            return join;
        }

        var joined = join ?? NewBlock();
        Seal(new MirGoto(joined));
        return joined;
    }

    /// <summary>A node made where no block is open is code no path reaches, which the translation never builds.</summary>
    private void RequireOpen()
    {
        if (_ended)
        {
            throw new InvalidOperationException("compiler bug: the MIR builder makes a node after a terminator, where no path reaches");
        }
    }

    /// <summary>
    /// The function, its parameters arriving in <paramref name="parameters"/>, which counts the levels of
    /// <paramref name="recursion"/>, or none when it is null, and returns a word of <paramref name="returns"/>, or none
    /// when it is null.
    /// </summary>
    public MirFunction Finish(MirFunctionName name, IReadOnlyList<MirLocal> parameters, MirRecursion? recursion, TypeId? returns) =>
        new(name, [.. _locals], parameters,
            [.. _blocks.Select((block, index) => block ?? throw new InvalidOperationException($"block {index} of {name} was never sealed"))], _declared, recursion, returns);
}
