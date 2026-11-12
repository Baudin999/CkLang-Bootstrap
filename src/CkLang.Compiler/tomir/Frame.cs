using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The function one instance translates to as it is built: its blocks, the local each binding of the HIR took, and the
/// translation of its body. It reads what the checker settled through <see cref="State"/>, and nothing else does, and
/// names each type by the id <paramref name="types"/> gives it.
/// </summary>
public sealed class Frame(FunctionState state, TypeTableBuilder types, IBodyTranslation body)
{
    private readonly Dictionary<HirNode, MirLocal> _locals = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirNode, MirPlace> _stored = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirLocalParameter, MirLocal> _closures = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The block a failed claim of the arithmetic translated now goes on at, by the error it would raise; null where a
    /// failed claim raises.
    /// </summary>
    private Func<RaiseKind, MirBlockId>? _answers;

    public FunctionState State => state;

    public IBodyTranslation Body { get; } = body;

    public MirFunctionBuilder Builder { get; } = new(types, state.Sink, state.Source);

    /// <summary>The id of the concrete type <paramref name="type"/> in the program's type table.</summary>
    public TypeId Id(CkType type) => types.Of(type);

    /// <summary>A word local of <paramref name="type"/>, which must be one scalar: no other value lowers to a word.</summary>
    public MirLocal NewLocal(LocalName? name, CkType type) =>
        type.Scalar ? Builder.NewLocal(name, type) : throw new InvalidOperationException($"compiler bug: a word local of `{type}`, which is stored in bytes");

    /// <summary>A word local of <paramref name="type"/> that <paramref name="binding"/> declares and names from here on.</summary>
    public MirLocal Bind(HirNode binding, CkType type) => Remember(binding, NewLocal(LocalName.Of(binding), type));

    /// <summary>
    /// The value stored in bytes at <paramref name="at"/>, which <paramref name="binding"/> names from here on where it
    /// lies: a local of its own, a parameter's address, or a pattern's subject or a part of it.
    /// </summary>
    public MirPlace BindAt(HirNode binding, MirPlace at) => Remember(binding, at);

    /// <summary>A local of <paramref name="type"/>, a value stored in bytes, named <paramref name="name"/> or a temporary when null.</summary>
    public MirPlace StoredLocal(LocalName? name, CkType type) => MirPlace.Of(Builder.NewLocal(name, type), Id(type));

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
    /// Where the value <paramref name="name"/> names lies when its binding names it where it lies, or null for a word: a
    /// name of a union that a test narrows to one side names that side, in the payload.
    /// </summary>
    public MirPlace? Placed(HirName name) => Placed(state.Binding(name)) is { } at ? Narrowed(name, at) : null;

    /// <summary>
    /// <paramref name="at"/>, where the binding of <paramref name="name"/> lies, or the side of it the name reads: where
    /// the binding holds a union and the tests around leave the name one side, the checker typed the read as that side.
    /// </summary>
    private MirPlace Narrowed(HirName name, MirPlace at) =>
        state.StoredOf(state.Binding(name)) is UnionType union && state.TypeOf(name) is var side && side != union
            ? at.Variant(union.Tag(side), Id(side))
            : at;

    /// <summary>Where the value <paramref name="binding"/> names lies when it names it where it lies, or null for a word.</summary>
    public MirPlace? Placed(HirNode binding) => _stored.TryGetValue(binding, out var at) ? at : null;

    /// <summary>
    /// The local <paramref name="binding"/>, a value of <paramref name="type"/>, names from here on as a call passes it,
    /// named <paramref name="name"/> or a temporary when null: a scalar in a word, and any other value as the address of
    /// the caller's.
    /// </summary>
    public MirLocal Arrives(HirNode binding, LocalName? name, CkType type) =>
        Passed(type, () => Remember(binding, NewLocal(name, type)), () => BindAt(binding, Pointed(name, type)).Local);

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
    /// reads, then an Int for each count of levels it carries; nothing for an instance of a function.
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
                captures.Add(Passed(capture.Type, () => Id(capture.Type), () => types.Address));
            }
        }

        foreach (var _ in state.Carried(passed))
        {
            captures.Add(Id(state.Int));
        }

        return types.Closure(captures);
    }

    /// <summary>
    /// How a call passes a value of <paramref name="type"/>, the one rule its caller and its callee share:
    /// <paramref name="word"/> for a scalar, which a word holds, and <paramref name="address"/> for any other value, which
    /// passes as the address where it lies.
    /// </summary>
    public static T Passed<T>(CkType type, Func<T> word, Func<T> address) => type.Scalar ? word() : address();

    /// <summary>
    /// Where the value stored in bytes that <paramref name="place"/> names lies, which a binding before it declared: the
    /// side of a union a test narrows the name to, as <see cref="Placed(HirName)"/> finds it.
    /// </summary>
    public MirPlace Stored(HirExpression place) =>
        place is HirName name && _stored.TryGetValue(state.Binding(name), out var at) ? Narrowed(name, at) : throw Unbound();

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

    /// <summary>Whether any of <paramref name="expressions"/> holds a statement that writes, a `mut … with`, an update or an append, in a block of its own.</summary>
    public static bool MayWrite(IEnumerable<HirExpression> expressions) => expressions.Any(Writes);

    private static bool Writes(HirNode node) => node is HirWriting || node.Children.Any(Writes);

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
        Builder.Emit(new MirCheckFits(value, Fits(type, types[Builder.IdOf(value)].Held, at.Id)));

    /// <summary>
    /// What <paramref name="translate"/> makes, every claim of the arithmetic it translates going on at the block
    /// <paramref name="answers"/> gives for the error it would raise, instead of raising it. A narrowing's claim is no
    /// arithmetic, and still holds only where the proofs prove it.
    /// </summary>
    public T Answering<T>(Func<RaiseKind, MirBlockId> answers, Func<T> translate)
    {
        var outer = _answers;
        _answers = answers;
        var made = translate();
        _answers = outer;
        return made;
    }

    /// <summary>
    /// The claim a leaf at <paramref name="within"/> makes of its answer, of the expression at <paramref name="claim"/>,
    /// that it is one <paramref name="type"/> holds, as <see cref="Fits"/> makes it, answered where the arithmetic
    /// translated now answers its failures.
    /// </summary>
    public MirFits Claim(IntegerType type, IntegerFormat within, SourceId claim) => Answered(Fits(type, within, claim));

    /// <summary>
    /// <paramref name="fits"/>, going on at the block that answers its failure when the arithmetic translated now
    /// answers them.
    /// </summary>
    private MirFits Answered(MirFits fits) => fits with { Answers = _answers?.Invoke(fits.Raises) };

    /// <summary>
    /// The claim of the expression at <paramref name="claim"/> that a value of <paramref name="within"/> is one
    /// <paramref name="type"/> holds: the values both hold.
    /// </summary>
    private static MirFits Fits(IntegerType type, IntegerFormat within, SourceId claim) =>
        new(Int128.Max(type.Min, within.Min), Int128.Min(type.Max, within.Max), NonZero: false, claim, Count: false, RaiseKind.IntegerOverflow,
            Named(type));

    /// <summary>The claim that the count the source at <paramref name="claim"/> keeps, of <paramref name="type"/>, is one its type holds.</summary>
    public static MirFits Counts(IntegerType type, SourceId claim) =>
        new(type.Min, type.Max, NonZero: false, claim, Count: true, RaiseKind.IntegerOverflow, Named(type));

    /// <summary>
    /// Raises <see cref="RaiseKind.DivideByZero"/>, or goes on where the arithmetic translated now answers it, unless
    /// <paramref name="divisor"/>, the divisor of a quotient or a remainder at <paramref name="at"/>, is not 0; the
    /// check claims it of the divisor's expression at <paramref name="claim"/>. It claims nothing else: its bounds are
    /// those of the type the divisor is held as, which the divisor keeps already, so an unsigned divisor's claim is 1
    /// up to that type's greatest, and a signed one's that type but 0.
    /// </summary>
    public void CheckDivisor(MirOperand divisor, IntegerType at, SourceId claim)
    {
        var held = types[Builder.IdOf(divisor)].Held;
        var fits = held.Signed
            ? new MirFits(held.Min, held.Max, NonZero: true, claim, Count: false, RaiseKind.DivideByZero, Named(at))
            : new MirFits(1, held.Max, NonZero: false, claim, Count: false, RaiseKind.DivideByZero, Named(at));
        Builder.Emit(new MirCheckFits(divisor, Answered(fits)));
    }

    /// <summary>
    /// Raises <see cref="RaiseKind.ShiftPastWidth"/>, or goes on where the arithmetic translated now answers it, unless
    /// <paramref name="amount"/>, the amount of a shift at <paramref name="at"/>, lies from 0 up to its width less 1,
    /// the bounds taken inside the amount's own type, which may be any integer type; the check claims it of the
    /// amount's expression at <paramref name="claim"/>.
    /// </summary>
    public void CheckAmount(MirOperand amount, IntegerType at, SourceId claim)
    {
        var within = types[Builder.IdOf(amount)].Held;
        var fits = new MirFits(Int128.Max(0, within.Min), Int128.Min(at.Bits - 1, within.Max), NonZero: false, claim, Count: false,
            RaiseKind.ShiftPastWidth, Named(at));
        Builder.Emit(new MirCheckFits(amount, Answered(fits)));
    }

    /// <summary><paramref name="type"/> as a claim names it: by its leaf, never by an alias, so `Int` is `i64`.</summary>
    private static ConcreteInteger Named(IntegerType type) => new(type.Leaf, type.Format);

    /// <summary>
    /// Runs <paramref name="callee"/> on <paramref name="arguments"/>, the word it returns into
    /// <paramref name="destination"/> when it returns one, and goes on in the block the call returns to.
    /// </summary>
    public void Call(MirFunctionId callee, IReadOnlyList<MirOperand> arguments, MirLocal? destination)
    {
        var returned = Builder.NewBlock();
        Builder.Seal(new MirCall(callee, arguments, destination, returned));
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
    private MirConstant Constant(Int128 value, TypeId type) =>
        types[type].Values is (var least, var greatest) && value >= least && value <= greatest
            ? new(value, type)
            : throw new InvalidOperationException($"compiler bug: the checker let through the value {value}, which `{types[type].Name}` does not hold");
}
