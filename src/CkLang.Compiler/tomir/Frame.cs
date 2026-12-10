using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The function one instance translates to as it is built: its blocks, the local each binding of the HIR took, and the
/// translation of its body. It reads what the checker settled through <see cref="State"/>, and nothing else does, and
/// names each type by the id <paramref name="types"/> gives it.
/// </summary>
public sealed class Frame(FunctionState state, TypeTableBuilder types, StaticTable statics, IBodyTranslation body)
{
    private readonly Dictionary<HirNode, MirLocal> _locals = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirNode, MirPlace> _stored = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirLocalParameter, MirLocal> _closures = new(ReferenceEqualityComparer.Instance);

    private ClaimAnswers? _answers;

    public FunctionState State => state;

    /// <summary>What a failed claim of the arithmetic translated here answers, made the first time a claim asks.</summary>
    public ClaimAnswers Answers => _answers ??= new ClaimAnswers(this);

    public IBodyTranslation Body { get; } = body;

    public MirFunctionBuilder Builder { get; } = new(types, state.Sink, state.Source);

    /// <summary>The id of the concrete type <paramref name="type"/> in the program's type table.</summary>
    public TypeId Id(CkType type) => types.Of(type);

    /// <summary>A word local of <paramref name="type"/>, which must be one scalar: no other value lowers to a word.</summary>
    public MirLocal NewLocal(LocalName? name, CkType type) =>
        type.Scalar ? Builder.NewLocal(name, type) : throw new InvalidOperationException($"compiler bug: a word local of `{type}`, which is stored in bytes");

    /// <summary>
    /// A word local of <paramref name="type"/> that <paramref name="binding"/> names from here on: the local it declares,
    /// or a temporary for the value coming down a pipe, which no name declares.
    /// </summary>
    public MirLocal Bind(HirNode binding, CkType type) => Remember(binding, NewLocal(binding is HirPiped ? null : LocalName.Of(binding), type));

    /// <summary>
    /// The value stored in bytes at <paramref name="at"/>, which <paramref name="binding"/> names from here on where it
    /// lies: a local of its own, a parameter's address, or a pattern's subject or a part of it.
    /// </summary>
    public MirPlace BindAt(HirNode binding, MirPlace at) => Remember(binding, at);

    /// <summary>
    /// A local of <paramref name="type"/>, a value stored in bytes, named <paramref name="name"/> or a temporary when
    /// null, which starts a new value here: what follows writes it before it reads it.
    /// </summary>
    public MirPlace StoredLocal(LocalName? name, CkType type)
    {
        var local = Builder.NewLocal(name, type);
        Builder.Emit(new MirFresh(local));
        return MirPlace.Of(local, Id(type));
    }

    /// <summary>
    /// A local of <paramref name="type"/>, a value stored in bytes, that holds its value across the places that write
    /// and read it, as a parameter's home in a self-call replaced in place does: no place starts a new value in it. It
    /// holds the value of no work of its own, so it is lowered from the node worked on.
    /// </summary>
    public MirPlace HeldLocal(CkType type) => MirPlace.Of(Builder.NewLowered(type), Id(type));

    /// <summary>
    /// The value of <paramref name="type"/> stored in bytes at the address a local of the address type holds, the local
    /// named <paramref name="name"/> or a temporary when null.
    /// </summary>
    public MirPlace Pointed(LocalName? name, CkType type) => MirPlace.Pointed(Builder.NewAddress(name), types.Address, Id(type));

    /// <summary>A temporary of <paramref name="type"/> that holds <paramref name="value"/>, and its read.</summary>
    public MirOperand Temporary(CkType type, MirRvalue value) => Holding(NewLocal(null, type), value);

    /// <summary>A temporary that holds the address of the value at <paramref name="at"/>, and its read.</summary>
    public MirOperand Address(MirPlace at) => Holding(Builder.NewAddress(null), new MirAddress(at));

    /// <summary>The local <paramref name="name"/> refers to, which a binding before it declared.</summary>
    public MirLocal Local(HirName name) => Local(state.Binding(name));

    /// <summary>The word local <paramref name="binding"/> names, which it declared before.</summary>
    public MirLocal Local(HirNode binding) => _locals.TryGetValue(binding, out var local) ? local : throw Unbound();

    /// <summary>The defect of a name whose binding took no local: every binding the body reads is translated before it.</summary>
    private static InvalidOperationException Unbound() => new("compiler bug: a name reads a binding that took no local");

    /// <summary>
    /// Where the binding <paramref name="name"/> reads lies when it names its value where it lies, or null for a word. A
    /// field of a state lies in its state's static object, a scalar among them. A name a test narrows to a side of its
    /// union reads that side of what lies here, as <see cref="DataTranslation.Narrowed"/> finds it.
    /// </summary>
    public MirPlace? Placed(HirName name)
    {
        var binding = state.Binding(name);
        if (binding is HirStateField field)
        {
            return Held(field);
        }

        return Placed(binding);
    }

    /// <summary>Where the value <paramref name="binding"/> names lies when it names it where it lies, or null for a word.</summary>
    public MirPlace? Placed(HirNode binding) => _stored.TryGetValue(binding, out var at) ? at : null;

    /// <summary>
    /// The local <paramref name="binding"/>, a value of <paramref name="type"/>, names from here on as a call passes it,
    /// named <paramref name="name"/> or a temporary when null: a scalar in a word, and any other value as the address of
    /// the caller's. A <paramref name="lent"/> value, a mut parameter's, arrives as the address of the caller's place,
    /// a scalar's too.
    /// </summary>
    public MirLocal Arrives(HirNode binding, LocalName? name, CkType type, bool lent) =>
        ParameterPassing.Passed(type, lent, () => Remember(binding, NewLocal(name, type)), () => BindAt(binding, Pointed(name, type)).Local);

    /// <summary>
    /// The local the closure passed for <paramref name="parameter"/>, of type `Fn`, arrives in, which a call to it, a
    /// call that passes it on and a lambda that reads it pass on.
    /// </summary>
    public MirLocal Closure(HirLocalParameter parameter) =>
        _closures.TryGetValue(parameter, out var local) ? local : throw new InvalidOperationException($"compiler bug: `{parameter.Name.Text}` took no closure");

    /// <summary>A local for the closure of the instance passed for <paramref name="parameter"/>, of type `Fn`, which it arrives in.</summary>
    public MirLocal Receives(HirLocalParameter parameter)
    {
        var local = Builder.NewClosure(ClosureOf(state.Bound(parameter)));
        _closures[parameter] = local;
        return local;
    }

    /// <summary>
    /// The closure type of <paramref name="passed"/>: what arrives with it, a word or an address for each capture of
    /// the lambda it is an instance of, and the closure type of the instance passed for a parameter of type `Fn` it
    /// reads; nothing for an instance of a function.
    /// </summary>
    public TypeId ClosureOf(FunctionInstance passed)
    {
        var captures = new List<TypeId>();
        foreach (var capture in state.Captures(passed))
        {
            if (capture.Passed is { } inner)
            {
                captures.Add(ClosureOf(inner));
            }
            else
            {
                captures.Add(ParameterPassing.Passed(capture.Type, () => Id(capture.Type), () => types.Address));
            }
        }

        return types.Closure(captures);
    }

    /// <summary>
    /// Where the value stored in bytes that <paramref name="place"/> names lies, which a binding before it declared, as
    /// <see cref="Placed(HirName)"/> finds it.
    /// </summary>
    public MirPlace Stored(HirExpression place)
    {
        if (Checker.Named.Constant(place) is { } constant)
        {
            return Static(constant, state.TypeOf(place));
        }

        if (place is HirMockMember read)
        {
            return Held(state.Field(read));
        }

        if (place is HirPiped piped)
        {
            return Placed(piped) ?? throw Unbound();
        }

        if (place is not HirName name)
        {
            throw Unbound();
        }

        return Placed(name) ?? throw Unbound();
    }

    /// <summary>
    /// Where <paramref name="field"/> of a state lies: at its field of the one writable static
    /// object of the state's record, which holds every field's value when the run starts and lies on cache lines of its
    /// own, so no other object shares a line with it.
    /// </summary>
    private MirPlace Held(HirStateField field)
    {
        var held = field.Declares.Value.State;
        var type = new RecordType(held.Record.Name.Text);
        var id = statics.Of(held, () => new MirStatic(Initial(held, type), State: held.Name.Text));
        var at = Pointed(null, type);
        Assign(at.Local, new MirStaticAddress(id));
        return Field(at, type, field.Name.Text).At;
    }

    /// <summary>What <paramref name="held"/>, of <paramref name="type"/>, holds when the run starts: each field's value, in order.</summary>
    private MirStaticRecord Initial(HirState held, RecordType type)
    {
        var values = new StaticValues(state, this);
        var fields = new List<MirStaticValue>();
        foreach (var field in held.Fields)
        {
            fields.Add(values.Of(state.Built(field), state.StoredOf(field)));
        }

        return new MirStaticRecord(fields, Id(type));
    }

    /// <summary>Where the field <paramref name="name"/> of the record of <paramref name="type"/> at <paramref name="record"/> lies, and its type.</summary>
    public (MirPlace At, CkType Type) Field(MirPlace record, RecordType type, string name)
    {
        var declared = state.RecordOf(type);
        if (declared.IndexOf(name) is not { } index)
        {
            throw new InvalidOperationException($"compiler bug: the checker let through the unknown field `{name}` of `{type}`");
        }

        var field = declared.Fields[index];
        return (record.Field(index, Id(field.Type)), field.Type);
    }

    /// <summary>
    /// Where <paramref name="constant"/>, a value of <paramref name="type"/>, lies: in the one static object every
    /// function that reads it addresses, which its value fills when the program is built, at the address a temporary
    /// holds from here on. The object takes no slot of this frame, and nothing writes it.
    /// </summary>
    private MirPlace Static(HirConst constant, CkType type)
    {
        var id = statics.Of(constant, () => new MirStatic(new StaticValues(state, this).Of(constant.Value, type), State: null));
        var at = Pointed(null, type);
        Assign(at.Local, new MirStaticAddress(id));
        return at;
    }

    /// <summary>
    /// <paramref name="operand"/>, read into a temporary of its type now when it reads a local a binding names, so a
    /// write that runs later leaves it holding what it read here. A constant, or a temporary nothing writes again, holds
    /// still already.
    /// </summary>
    public MirOperand Kept(MirOperand operand) =>
        operand is MirRead read && _locals.ContainsValue(read.Local) ? Holding(Builder.NewLike(read.Local), new MirUse(operand)) : operand;

    /// <summary><paramref name="local"/>, once it holds <paramref name="value"/>, as its read.</summary>
    private MirOperand Holding(MirLocal local, MirRvalue value)
    {
        Assign(local, value);
        return new MirRead(local);
    }

    /// <summary>
    /// Whether any of <paramref name="expressions"/> holds a statement that writes, a `mut … with` or an update, in a block
    /// of its own, or a call that lends a place to a mut parameter, as `xs.append(ys)` does.
    /// </summary>
    public bool MayWrite(IEnumerable<HirExpression> expressions) => expressions.Any(Writes);

    private bool Writes(HirNode node)
    {
        if (node is HirWriting)
        {
            return true;
        }

        if (node is HirCalling call && State.Lends(call))
        {
            return true;
        }

        return node.Children.Any(Writes);
    }

    private MirLocal Remember(HirNode binding, MirLocal local)
    {
        _locals[binding] = local;
        return local;
    }

    private MirPlace Remember(HirNode binding, MirPlace at)
    {
        _stored[binding] = at;
        return at;
    }

    public void Assign(MirLocal target, MirOperand value) => Assign(target, new MirUse(value));

    /// <summary>
    /// The claim of a narrowing that <paramref name="value"/> is one <paramref name="type"/> holds, its bounds taken inside
    /// the type of the value, claimed of the expression at <paramref name="at"/>: the proofs remove it or refuse it.
    /// </summary>
    public void CheckFits(MirOperand value, IntegerType type, HirSpan at) =>
        Builder.Emit(new MirCheckFits(value, Fits(type, types[Builder.IdOf(value)].Held, at.Id, RaiseKind.IntegerOverflow)));

    /// <summary>
    /// The claim of the expression at <paramref name="claim"/> that a value of <paramref name="within"/> is one
    /// <paramref name="type"/> holds: the values both hold. A value that does not raises <paramref name="raises"/>.
    /// </summary>
    public static MirFits Fits(IntegerType type, IntegerFormat within, SourceId claim, RaiseKind raises) =>
        new(Int128.Max(type.Min, within.Min), Int128.Min(type.Max, within.Max), NonZero: false, claim, Count: false, raises, Named(type));

    /// <summary>The claim that the count the source at <paramref name="claim"/> keeps, of <paramref name="type"/>, is one its type holds.</summary>
    public static MirFits Counts(IntegerType type, SourceId claim) =>
        new(type.Min, type.Max, NonZero: false, claim, Count: true, RaiseKind.IntegerOverflow, Named(type));

    /// <summary>
    /// Raises <see cref="RaiseKind.DivideByZero"/>, or goes on where <paramref name="spelling"/> answers it, unless
    /// <paramref name="divisor"/>, the divisor of a quotient or a remainder at <paramref name="at"/>, is not 0; the
    /// check claims it of the divisor's expression at <paramref name="claim"/>. It claims nothing else: its bounds are
    /// those of the type the divisor is held as, which the divisor keeps already, so an unsigned divisor's claim is 1
    /// up to that type's greatest, and a signed one's that type but 0.
    /// </summary>
    public void CheckDivisor(MirOperand divisor, IntegerType at, SourceId claim, ArithmeticSpelling? spelling)
    {
        var held = types[Builder.IdOf(divisor)].Held;
        var fits = held.Signed
            ? new MirFits(held.Min, held.Max, NonZero: true, claim, Count: false, RaiseKind.DivideByZero, Named(at))
            : new MirFits(1, held.Max, NonZero: false, claim, Count: false, RaiseKind.DivideByZero, Named(at));
        Answers.Check(divisor, fits, spelling);
    }

    /// <summary>
    /// Raises <see cref="RaiseKind.ShiftPastWidth"/>, or goes on where <paramref name="spelling"/> answers it, unless
    /// <paramref name="amount"/>, the amount of a shift at <paramref name="at"/>, lies from 0 up to its width less 1,
    /// the bounds taken inside the amount's own type, which may be any integer type; the check claims it of the
    /// amount's expression at <paramref name="claim"/>.
    /// </summary>
    public void CheckAmount(MirOperand amount, IntegerType at, SourceId claim, ArithmeticSpelling? spelling)
    {
        var within = types[Builder.IdOf(amount)].Held;
        var fits = new MirFits(Int128.Max(0, within.Min), Int128.Min(at.Bits - 1, within.Max), NonZero: false, claim, Count: false,
            RaiseKind.ShiftPastWidth, Named(at));
        Answers.Check(amount, fits, spelling);
    }

    /// <summary><paramref name="type"/> as a claim names it: by its leaf, never by an alias, so `Int` is `i64`.</summary>
    private static ConcreteInteger Named(IntegerType type) => new(type.Leaf, type.Format);

    /// <summary>
    /// Runs <paramref name="callee"/> on <paramref name="arguments"/>, the word it returns into
    /// <paramref name="destination"/> when it returns one, and goes on in the block the call returns to. The call is of
    /// the source at <paramref name="at"/>, the call the program writes, an <paramref name="operation"/> of an effect or not,
    /// which <paramref name="lends"/> a place mut or not, or the <paramref name="door"/> a literal goes through, which runs
    /// while compiling.
    /// </summary>
    public void Call(MirFunctionId callee, IReadOnlyList<MirOperand> arguments, bool operation, MirLocal? destination, SourceId at, MirDoor? door = null, bool lends = false)
    {
        var returned = Builder.NewBlock();
        State.Sink.Within(at, () => Builder.Seal(new MirCall(callee, arguments, destination, returned, operation) { Door = door, Lends = lends }));
        Builder.Start(returned);
    }

    public void Assign(MirLocal target, MirRvalue value) => Builder.Emit(new MirAssign(target, value));

    /// <summary>
    /// Whether <paramref name="word"/> is <paramref name="constant"/>, a value of its type, or is not when
    /// <paramref name="negated"/>.
    /// </summary>
    public MirCompare Compared(MirOperand word, Int128 constant, bool negated) =>
        new(negated ? FloorOperation.NotEqual : FloorOperation.Equal, word, Constant(constant, Builder.IdOf(word)), null);

    /// <summary>The constant <paramref name="value"/> of <paramref name="type"/>.</summary>
    public MirConstant Constant(Int128 value, CkType type) => Constant(value, Id(type));

    /// <summary>
    /// The word of <paramref name="type"/>, a scalar, that a value takes in a block no path reaches: the encoding 0,
    /// which no run ever reads, so it takes no local.
    /// </summary>
    public MirConstant Unreached(CkType type) => new(0, Id(type));

    /// <summary>The constant of the float type <paramref name="type"/> whose IEEE 754 encoding is <paramref name="encoding"/>.</summary>
    public MirConstant Float(ulong encoding, CkType type) => new(encoding, Id(type));

    /// <summary>
    /// The constant <paramref name="value"/> of the scalar type <paramref name="type"/>. The checker refuses a known value
    /// its type does not hold, so one here is a compiler bug.
    /// </summary>
    public MirConstant Constant(Int128 value, TypeId type) =>
        types[type].Values is (var least, var greatest) && value >= least && value <= greatest
            ? new(value, type)
            : throw new InvalidOperationException($"compiler bug: the checker let through the value {value}, which `{types[type].Name}` does not hold");
}
