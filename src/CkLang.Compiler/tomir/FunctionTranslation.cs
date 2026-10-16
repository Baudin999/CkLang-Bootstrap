using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Translates one checked function from its HIR to MIR in one pass over its statements and expressions. Every `let`
/// takes a local of its own type, and every value an expression computes a temporary of the expression's type. A
/// condition the checker knows takes its branch here, and the other branch translates to nothing. Each parameter
/// arrives in a local of its own. Anything this slice does not translate yet is refused at the node.
/// </summary>
public sealed class FunctionTranslation : IHirStatementVisitor<bool>, IHirExpressionVisitor<MirOperand>
{
    private const string Rebuilt = "The back end is rebuilt as HIR to MIR to LIR, one slice at a time; tests/not-ported.txt lists what does not compile yet.";
    private const string LoweredLeaves = "This compiler lowers the integer leaves of Floor.ckh at Bool and at every integer type a word holds, which is every one but u64, so far.";

    /// <summary>The leaves whose result may leave a narrower type than the word, so a check that it fits follows them.</summary>
    private static readonly IReadOnlySet<FloorOperation> Bounded = new HashSet<FloorOperation>
    {
        FloorOperation.Add, FloorOperation.Subtract, FloorOperation.Multiply, FloorOperation.SignedDivide, FloorOperation.Negate,
    };

    private readonly MirFunctionBuilder _builder = new();
    private readonly Dictionary<HirNode, MirLocal> _locals = new(ReferenceEqualityComparer.Instance);
    private readonly CheckedProgram _program;
    private readonly Layouts _layouts;
    private readonly Func<HirFn, MirFunctionId> _callee;

    private FunctionTranslation(CheckedProgram program, Layouts layouts, Func<HirFn, MirFunctionId> callee)
    {
        _program = program;
        _layouts = layouts;
        _callee = callee;
    }

    /// <summary>
    /// <paramref name="fn"/> as the MIR function <paramref name="name"/>, which returns its body's value. A call names
    /// its callee by the function <paramref name="callee"/> answers for it.
    /// </summary>
    public static MirFunction Translate(MirFunctionName name, HirFn fn, CheckedProgram program, Layouts layouts, Func<HirFn, MirFunctionId> callee)
    {
        var translation = new FunctionTranslation(program, layouts, callee);
        var parameters = translation.Parameters(fn.Signature.Parameters.Parameters);
        var body = fn.Body!;
        translation.Statements(body.Statements);
        var result = translation.Converted(body.Tail!, program.Read(fn.Signature.Result));
        translation._builder.Seal(new MirReturn(result));
        return translation._builder.Finish(name, parameters, layouts);
    }

    /// <summary>A local for each parameter, in order, which the call writes before the body runs.</summary>
    private IReadOnlyList<MirLocal> Parameters(IReadOnlyList<HirValueParameter> parameters)
    {
        if (parameters.Count > MirFunction.MostParameters)
        {
            var past = parameters[MirFunction.MostParameters];
            throw Refuse.At(past.Span, $"a function of more than {MirFunction.MostParameters} parameters does not lower to MIR yet", Rebuilt,
                ErrorCodes.NotLowered);
        }

        return [.. parameters.Select(parameter =>
        {
            var local = NewLocal(parameter.Span, parameter.Name.Text, _program.StoredOf(parameter));
            _locals[parameter] = local;
            return local;
        })];
    }

    public bool VisitLet(HirLet let)
    {
        var binding = let.Binding;
        var type = _program.StoredOf(binding);
        var local = NewLocal(binding.Span, binding.Name.Text, type);
        Assign(local, Converted(binding.Value, type));
        _locals[binding] = local;
        return true;
    }

    /// <summary>`name with mut value;` writes the local the name refers to; a field or an element does not lower yet.</summary>
    public bool VisitWrite(HirWrite write)
    {
        if (write.Target is not HirName name)
        {
            throw NotYet(write.Target);
        }

        Assign(Local(name), Converted(write.Value, _program.TypeOf(write.Target)));
        return true;
    }

    public bool VisitAppend(HirAppend append) => throw NotYet(append.Span);

    /// <summary>A `while&lt;N&gt;` or a `for` over a number; a `for` over a list does not lower yet.</summary>
    public bool VisitLoop(HirLoop loop)
    {
        if (loop.Head is HirWhile head)
        {
            While(head, loop.Body);
        }
        else
        {
            Over((HirOver)loop.Head, loop.Body);
        }

        return true;
    }

    /// <summary>
    /// `while&lt;N&gt; condition`: a counter counts the iterations, and a guard raises before iteration N+1 begins. The
    /// raise comes after the body, so the guard falls through into the body.
    /// </summary>
    private void While(HirWhile head, HirBlock body)
    {
        var counter = Counter(head.Span);
        var top = _builder.NewBlock();
        var guard = _builder.NewBlock();
        var start = _builder.NewBlock();
        var exceeded = _builder.NewBlock();
        var exit = _builder.NewBlock();
        _builder.Seal(new MirGoto(top));

        _builder.Start(top);
        _builder.Seal(new MirBranch(Translate(head.Condition), guard, exit));

        _builder.Start(guard);
        _builder.Seal(new MirBranch(Below(head.Span, counter, _program.Read(head.Most)!.Value), start, exceeded));

        _builder.Start(start);
        Count(counter);
        Statements(body.Statements);
        _builder.Seal(new MirGoto(top));

        _builder.Start(exceeded);
        _builder.Seal(new MirRaise(RaiseKind.IterationBoundExceeded));

        _builder.Start(exit);
    }

    /// <summary>
    /// `for i in N`: a counter runs from 0 below N, and each iteration first writes it into the loop's variable, and into
    /// its index when one is written.
    /// </summary>
    private void Over(HirOver head, HirBlock body)
    {
        if (_program.Read(head.Most) is not { } most)
        {
            throw NotYet(head.Iterable);
        }

        var counter = Counter(head.Span);
        var variables = new List<MirLocal>();
        foreach (var variable in new[] { head.Value, head.Index }.OfType<HirLoopVariable>())
        {
            var local = NewLocal(variable.Span, variable.Name.Text, _program.StoredOf(variable));
            _locals[variable] = local;
            variables.Add(local);
        }

        var top = _builder.NewBlock();
        var start = _builder.NewBlock();
        var exit = _builder.NewBlock();
        _builder.Seal(new MirGoto(top));

        _builder.Start(top);
        _builder.Seal(new MirBranch(Below(head.Span, counter, most), start, exit));

        _builder.Start(start);
        foreach (var variable in variables)
        {
            Assign(variable, new MirRead(counter));
        }

        Count(counter);
        Statements(body.Statements);
        _builder.Seal(new MirGoto(top));

        _builder.Start(exit);
    }

    /// <summary>A loop's counter, an Int that starts at 0.</summary>
    private MirLocal Counter(HirSpan at)
    {
        var counter = NewLocal(at, null, _program.Int);
        Assign(counter, Constant(0));
        return counter;
    }

    /// <summary>Whether <paramref name="counter"/> lies below <paramref name="most"/>, a Bool the loop branches on.</summary>
    private MirOperand Below(HirSpan at, MirLocal counter, Int128 most)
    {
        var below = NewLocal(at, null, _program.Bool);
        _builder.Emit(new MirAssign(below, Leaf(FloorOperation.SignedLess, new MirRead(counter), Constant(most))));
        return new MirRead(below);
    }

    /// <summary>The counter counts one more iteration.</summary>
    private void Count(MirLocal counter) =>
        _builder.Emit(new MirAssign(counter, Leaf(FloorOperation.Add, new MirRead(counter), Constant(1))));

    /// <summary>A comprehension's yield lowers with the comprehension, which does not lower yet.</summary>
    public bool VisitYield(HirYield yield) => throw NotYet(yield.Span);

    /// <summary>An `if` whose value is unused: each branch its statements alone.</summary>
    public bool VisitIfStatement(HirIfStatement statement)
    {
        Branch(statement.If, block => Statements(block.Statements));
        return true;
    }

    public bool VisitMatchStatement(HirMatchStatement statement) => throw NotYet(statement.Span);

    public MirOperand VisitInteger(HirInteger integer) => Constant(integer.Known);

    public MirOperand VisitBool(HirBool literal) => Constant(BoolType.Truth(literal.Value));

    /// <summary>A name reads the local it refers to; one that builds a variant does not lower yet.</summary>
    public MirOperand VisitName(HirName name) =>
        _program.Read(name.Builds) is not null ? throw NotYet(name) : new MirRead(Local(name));

    /// <summary>
    /// The leaf the checker resolved, over its arguments in order, into a temporary of the application's type. A sum,
    /// difference, product, signed quotient or negation at a type narrower than the word is checked to fit it.
    /// </summary>
    public MirOperand VisitApply(HirApply apply)
    {
        var resolved = _program.Read(apply.Resolved)!;
        var (operation, at) = resolved.Integer is { } integer && IntegerType.LoweringWord.HoldsAll(integer)
            && resolved.Leaf.Operation is { } lowered && resolved.Arguments.Count == resolved.Leaf.Arity
                ? (lowered, integer)
                : throw Refuse.At(apply.Span, apply.Operator,
                    $"`{apply.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
                    LoweredLeaves, ErrorCodes.NotLowered);
        var arguments = resolved.Arguments.Select(Translate).ToList();
        var result = NewLocal(apply.Span, null, _program.TypeOf(apply));
        _builder.Emit(new MirAssign(result, new MirLeaf(operation, at.Format, arguments)));
        if (Bounded.Contains(operation) && !at.HoldsAll(IntegerType.LoweringWord))
        {
            CheckFits(new MirRead(result), at);
        }

        return new MirRead(result);
    }

    /// <summary>`value::&lt;T&gt;`: the value, checked to fit T when T is a narrower integer and the value is not known.</summary>
    public MirOperand VisitCoercion(HirCoercion coercion) => Converted(coercion.Value, _program.TypeOf(coercion));

    /// <summary>An `if` whose value is used: each branch writes its value into one temporary, which the `if` answers.</summary>
    public MirOperand VisitIf(HirIf conditional)
    {
        var type = _program.TypeOf(conditional);
        var result = NewLocal(conditional.Span, null, type);
        Branch(conditional, block =>
        {
            Statements(block.Statements);
            Assign(result, Converted(block.Tail!, type));
        });
        return new MirRead(result);
    }

    public MirOperand VisitString(HirString literal) => throw NotYet(literal);

    public MirOperand VisitList(HirList list) => throw NotYet(list);

    public MirOperand VisitRecord(HirRecord record) => throw NotYet(record);

    public MirOperand VisitLambda(HirLambda lambda) => throw NotYet(lambda);

    public MirOperand VisitMatch(HirMatch match) => throw NotYet(match);

    public MirOperand VisitTypeTest(HirTypeTest test) => throw NotYet(test);

    public MirOperand VisitPath(HirPath path) => throw NotYet(path);

    /// <summary>
    /// A call the checker read to a function that takes no type parameters: each argument converted to its parameter's
    /// type, in the callee's order, and the result into a temporary of the call's type, after which the block the call
    /// returns to goes on. A call through a parameter of type `Fn`, or one that builds, reads a length or defers, does
    /// not lower yet.
    /// </summary>
    public MirOperand VisitCall(HirCall call)
    {
        if (_program.Read(call.Site) is not { Applied: null, Types: [], Callee: { Body: not null } callee } site
            || _program.Read(callee.Generics) is not [])
        {
            throw NotYet(call);
        }

        var parameters = callee.Signature.Parameters.Parameters;
        var arguments = site.Arguments.Select((argument, index) => Converted(argument, _program.StoredOf(parameters[index]))).ToList();
        var result = NewLocal(call.Span, null, _program.TypeOf(call));
        var returned = _builder.NewBlock();
        _builder.Seal(new MirCall(_callee(callee), arguments, result, returned));
        _builder.Start(returned);
        return new MirRead(result);
    }

    public MirOperand VisitField(HirField field) => throw NotYet(field);

    public MirOperand VisitIndex(HirIndex index) => throw NotYet(index);

    public MirOperand VisitCollect(HirCollect collect) => throw NotYet(collect);

    private MirOperand Translate(HirExpression expression) => expression.Accept(this);

    /// <summary>
    /// <paramref name="expression"/> as a value of <paramref name="type"/>. Only an integer narrowing does work: a value
    /// the checker knows it already fitted, and any other is checked to fit.
    /// </summary>
    private MirOperand Converted(HirExpression expression, CkType type)
    {
        var value = Translate(expression);
        if (_program.TypeOf(expression) is IntegerType wide && type is IntegerType narrow && !narrow.HoldsAll(wide)
            && expression.Accept(_program.Known) is null)
        {
            CheckFits(value, narrow);
        }

        return value;
    }

    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>. A
    /// condition the checker knows takes its branch here, and the other branch translates to nothing; a decided `is`
    /// test's subject still does its work. Any other condition branches to one block per branch, each going on to the
    /// join.
    /// </summary>
    private void Branch(HirIf choice, Action<HirBlock> each)
    {
        if (_program.Picks(choice, out var taken, out var decided))
        {
            if (decided is { Subject: not HirName })
            {
                Translate(decided.Subject);
            }

            if (taken is not null)
            {
                each(taken);
            }

            return;
        }

        var then = _builder.NewBlock();
        var join = _builder.NewBlock();
        var otherwise = choice.Otherwise is null ? join : _builder.NewBlock();
        _builder.Seal(new MirBranch(Translate(choice.Condition), then, otherwise));
        Arm(then, join, () => each(choice.Then));
        if (choice.Otherwise is { } block)
        {
            Arm(otherwise, join, () => each(block));
        }

        _builder.Start(join);
    }

    /// <summary>The block <paramref name="start"/> runs <paramref name="body"/>, then goes on to <paramref name="join"/>.</summary>
    private void Arm(MirBlockId start, MirBlockId join, Action body)
    {
        _builder.Start(start);
        body();
        _builder.Seal(new MirGoto(join));
    }

    private void Statements(IEnumerable<HirStatement> statements)
    {
        foreach (var statement in statements)
        {
            statement.Accept(this);
        }
    }

    private void Assign(MirLocal target, MirOperand value) => _builder.Emit(new MirAssign(target, new MirUse(value)));

    /// <summary>Raises unless <paramref name="value"/> is one <paramref name="type"/> holds, its bounds taken inside the word.</summary>
    private void CheckFits(MirOperand value, IntegerType type)
    {
        var word = IntegerType.LoweringWord;
        _builder.Emit(new MirCheckFits(value, (long)Int128.Max(type.Min, word.Min), (long)Int128.Min(type.Max, word.Max)));
    }

    /// <summary>
    /// The constant of <paramref name="value"/>. The checker refuses a known value past the word, so one here is a
    /// compiler bug.
    /// </summary>
    private static MirConstant Constant(Int128 value) =>
        IntegerType.LoweringWord.Holds(value)
            ? new((long)value)
            : throw new InvalidOperationException($"compiler bug: the checker let through the value {value}, past the signed 64-bit word");

    /// <summary>An operation on the loop's own counter, at Int, which a word holds.</summary>
    private MirLeaf Leaf(FloorOperation operation, MirOperand left, MirOperand right) => new(operation, _program.Int.Format, [left, right]);

    /// <summary>The local <paramref name="name"/> refers to, which a `let` before it declared.</summary>
    private MirLocal Local(HirName name) =>
        _locals.TryGetValue(Named.Local(Named.Of(name, _program.Phase))!, out var local) ? local : throw NotYet(name);

    /// <summary>A local of <paramref name="type"/>, which must be one scalar: no other value lowers to MIR yet.</summary>
    private MirLocal NewLocal(HirSpan at, string? name, CkType type) =>
        _layouts.IsScalar(type)
            ? _builder.NewLocal(name)
            : throw Refuse.At(at, $"a value of type `{type}` does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);

    private static DiagnosticException NotYet(HirExpression expression) =>
        Refuse.At(expression, $"`{Refuse.Text(expression)}` does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);

    private static DiagnosticException NotYet(HirSpan at) =>
        Refuse.At(at, $"`{Refuse.Text(at)}` does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);
}
