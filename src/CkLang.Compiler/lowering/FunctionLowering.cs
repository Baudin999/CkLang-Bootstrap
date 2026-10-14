using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers one checked function to blocks of IR in one recursive pass over its statements and expressions. Every
/// scalar parameter, local and temporary gets a slot in the function's region, and the layout layer places them; a
/// temporary dies with the statement it was made in. Every offset is the layout layer's answer.
/// <para>
/// An expression lowers to where its value lies. A record, variant or list literal is written straight into its
/// destination, and a call that returns a record or a list is handed the destination, so nothing is copied.
/// </para>
/// <para>
/// A call lowers the way flow decided: folded, it is its constant; substituted, its leaf's expression lowers here
/// with each parameter read as its argument. Otherwise it binds once, every argument before any parameter: inlined,
/// its callee's body lowers here under that binding; wrapped, it enters the specialization of that binding.
/// </para>
/// <para>
/// Every name means what the one <see cref="NameTable"/> of the program says for its function's open instance. Every
/// parameter and local is named function plus name, as `first_n`.
/// </para>
/// <para>
/// A parameter of type `Fn` binds to a lambda or a function, never to a value. A call to it lowers the lambda's body
/// there, its parameters bound like an inlined callee's and every other name read by place where the lambda was
/// written, or calls the function the way flow decided for that site.
/// </para>
/// </summary>
public sealed class FunctionLowering : IHirStatementVisitor<bool>, IHirExpressionVisitor<LoweredValue>
{
    private const string CallReturn = "call_return";

    private const string ThenLabel = "if_then";
    private const string ElseLabel = "if_else";
    private const string JoinLabel = "if_join";

    private const string ArmLabel = "match_arm";
    private const string NextArmLabel = "match_next";
    private const string MatchJoinLabel = "match_join";

    private const string LoopHead = "while_head";
    private const string LoopGuard = "while_guard";
    private const string LoopExceeded = "while_exceeded";
    private const string LoopBody = "while_body";
    private const string LoopExit = "while_exit";

    private readonly IrBuilder _builder;
    private readonly Dictionary<HirLet, LoweredValue.Placed> _results = new(ReferenceEqualityComparer.Instance);
    private readonly CheckedProgram _program;
    private readonly IReadOnlyDictionary<CallSite, CallDecision> _flow;
    private readonly Layouts _layouts;
    private readonly Specializations _specializations;
    private readonly Words _words;
    private readonly NameTable _names;
    private readonly string _symbol;

    private FunctionLowering(string symbol, CheckedProgram program, IReadOnlyDictionary<CallSite, CallDecision> flow, Layouts layouts,
        Specializations specializations, NameTable names)
    {
        _symbol = symbol;
        _names = names;
        _program = program;
        _flow = flow;
        _layouts = layouts;
        _specializations = specializations;
        _builder = new IrBuilder(program.Int, symbol);
        _words = new Words(_builder, layouts, program.Known);
    }

    /// <summary>
    /// <paramref name="fn"/> under the symbol and region name of one specialization, its parameters bound first by
    /// <paramref name="binding"/>, which a function nothing calls has none of, with <paramref name="fn"/> open in
    /// <paramref name="names"/>.
    /// </summary>
    public static IrFunction Lower(string symbol, string name, HirFn fn, CallBinding? binding, CheckedProgram program,
        IReadOnlyDictionary<CallSite, CallDecision> flow, Layouts layouts, Specializations specializations, NameTable names)
    {
        var lowering = new FunctionLowering(symbol, program, flow, layouts, specializations, names);
        var parameters = names.Open(fn, binding?.Types ?? [], () =>
        {
            var bound = lowering.BindSignature(fn, binding);
            lowering.LowerBody(fn, binding?.Result);
            return bound;
        });
        return lowering._builder.Finish(name, layouts, [.. parameters.Select(parameter => parameter.Place)]);
    }

    /// <summary>
    /// Each parameter of <paramref name="fn"/> bound by <paramref name="binding"/>, none written: one of type `Fn` to
    /// the lambda or function it passes, any other to its argument.
    /// </summary>
    private IReadOnlyList<LoweredValue.Placed> BindSignature(HirFn fn, CallBinding? binding)
    {
        foreach (var (parameter, passed) in fn.Signature.Parameters.Parameters.Where(IsFn).Zip(binding?.Passed ?? []))
        {
            _names.Pass(parameter, passed);
        }

        return Bind(Values(fn).Select(parameter => ((HirNode)parameter, parameter.Name)), binding?.Parameters);
    }

    /// <summary>The parameters of <paramref name="fn"/> that bind a value, every one not of type `Fn`.</summary>
    private IEnumerable<HirValueParameter> Values(HirFn fn) => fn.Signature.Parameters.Parameters.Where(parameter => !IsFn(parameter));

    /// <summary>Each of <paramref name="parameters"/>, a declaration and the name it writes, bound to its argument, none written.</summary>
    private IReadOnlyList<LoweredValue.Placed> Bind(IEnumerable<(HirNode Declaration, Token Name)> parameters, IReadOnlyList<LoweredValue>? arguments) =>
        [.. parameters.Select((parameter, index) => _names.Bind(parameter.Declaration, Parameter(parameter, arguments?[index])))];

    /// <summary>Whether <paramref name="parameter"/> is of type `Fn`, which binds a lambda or a function and no value.</summary>
    private bool IsFn(HirValueParameter parameter) => _program.StoredOf(parameter) is FnType;

    /// <summary>
    /// A scalar result travels in a register as a word. A record or list result is written into the destination
    /// <paramref name="result"/> of the binding instead.
    /// </summary>
    private void LowerBody(HirFn fn, LoweredValue.Placed? result)
    {
        if (result is { } destination && !_layouts.IsScalar(destination.Stored))
        {
            WriteBodyInto(fn.Body!.Statements, fn.Body.Tail!, destination);
            _builder.Seal(new IrReturn(null));
            return;
        }

        LowerStatements(fn.Body!.Statements);
        _builder.Seal(new IrReturn(_words.AsWord(Lower(fn.Body.Tail!))));
    }

    /// <summary>A local the body's tail names is the result's destination itself, and takes no slot of its own.</summary>
    public bool VisitLet(HirLet let)
    {
        var binding = let.Binding;
        var type = StoredOf(binding);
        var place = _results.Remove(let, out var result) ? result.Place : IrPlace.Of(_builder.NewSlot(type, _names.Name(binding, binding.Name)));
        WriteInto(place, type, binding.Value);
        _names.Bind(binding, new LoweredValue.Placed(place, type));
        return true;
    }

    /// <summary>
    /// The value is computed first, into a temporary when it is a literal, so a value that reads the place it
    /// writes reads it whole; a leaf writes a word-typed local itself, since it reads its words first. `xs[i] with mut
    /// v` may append: i at the live length grows the list by one. So does each element of `xs with mut xs ++ [v]`, each
    /// computed before it is appended, so an element that reads the list reads it as it was.
    /// </summary>
    public bool VisitAppend(HirAppend append)
    {
        var type = (ListType)TypeOf(append.Target);
        var list = _words.Place(Lower(append.Target));
        foreach (var added in append.Added.Elements)
        {
            var value = Converted(added, type.Element);
            _words.Store(Grow(list, type), type.Element, value);
        }

        return true;
    }

    public bool VisitWrite(HirWrite write)
    {
        var type = TypeOf(write.Target);
        if (write.Target is HirName name)
        {
            var local = _words.Place(Lower(name));
            _words.Store(local, type, LowerWritingLeafInto(write.Value, Into(local, type)));
            return true;
        }

        var written = Lower(write.Value);
        var target = write.Target is HirIndex index
            ? Element(index, (at, length) => new IrReserveWrite(at, length.Place, length.Kind, length.Capacity)).Place
            : _words.Place(Lower(write.Target));
        _words.Store(target, type, written);
        return true;
    }

    /// <summary>
    /// A `while&lt;N&gt;` has a guard that counts the iterations and raises before iteration N+1 begins. A `for` needs no
    /// guard: over a list it goes on while its counter lies below the live length, which never passes the capacity, and
    /// over a known N while the counter lies below N.
    /// </summary>
    public bool VisitLoop(HirLoop loop)
    {
        if (loop.Head is HirWhile head)
        {
            Loop((_, yes, no) =>
            {
                Jump(head.Condition, yes, no);
                return null;
            }, _program.Read(head.Most), _ => { }, () => Valueless(loop.Body));
            return true;
        }

        Over((HirOver)loop.Head, () => Valueless(loop.Body));
        return true;
    }

    /// <summary>A comprehension's yield lowers with the comprehension, which appends what it yields; it stands as no statement.</summary>
    public bool VisitYield(HirYield yield) => throw new InvalidOperationException("a yield lowers with its comprehension, never as a statement");

    /// <summary>An `if` whose value is unused.</summary>
    public bool VisitIfStatement(HirIfStatement statement)
    {
        Valueless(statement.If);
        return true;
    }

    /// <summary>A `match` whose value is unused.</summary>
    public bool VisitMatchStatement(HirMatchStatement statement)
    {
        Match(statement.Match, Valueless);
        return true;
    }

    /// <summary>A name reads its value, or builds the variant it names bare, as `Red` does where a Color is expected.</summary>
    public LoweredValue VisitName(HirName name)
    {
        if (_program.Read(name.Builds) is not null)
        {
            return Temporary(name);
        }

        var declaration = Named.Local(Named.Of(name, _program.Phase))!;
        var meaning = _names.Of(declaration);
        return meaning.Slot ?? Converted(meaning.Argument!, StoredOf(declaration));
    }

    public LoweredValue VisitInteger(HirInteger literal) => _builder.Word(IrOperand.Constant.Of(literal.Known));

    public LoweredValue VisitString(HirString literal) => Temporary(literal);

    public LoweredValue VisitList(HirList list) => Temporary(list);

    public LoweredValue VisitRecord(HirRecord record) => Temporary(record);

    public LoweredValue VisitCollect(HirCollect collect) => Temporary(collect);

    public LoweredValue VisitBool(HirBool literal) => _builder.Word(IrOperand.Constant.Of(BoolType.Truth(literal.Value)));

    /// <summary>A lambda is no value: its body lowers where the parameter it is bound to is called.</summary>
    public LoweredValue VisitLambda(HirLambda lambda) =>
        throw new InvalidOperationException("a lambda lowers where its parameter is called, never as a value");

    /// <summary>
    /// A test of a data value tests its tag the way a match arm does. A test the compiler decides, such as one of a
    /// guarded type parameter in the specialisation open now, is a constant, after its subject does its work.
    /// </summary>
    public LoweredValue VisitTypeTest(HirTypeTest test)
    {
        if (_program.Decides(test, TypeOf(test.Subject)) is not { } holds)
        {
            return _builder.Word(Holds(Tested(test)));
        }

        Decided(test);
        return _builder.Word(new IrOperand.Constant(holds ? 1 : 0));
    }

    /// <summary>
    /// The subject of an `is` test the compiler decides still lowers when it does work, such as a variant built in
    /// place, as a known match's subject does; a name does none.
    /// </summary>
    private void Decided(HirTypeTest test)
    {
        if (test.Subject is not HirName)
        {
            Lower(test.Subject);
        }
    }

    /// <summary>An `is` test the compiler leaves to run time: its subject's key tested the way a match arm tests it.</summary>
    private IrCompare Tested(HirTypeTest test)
    {
        var subject = Lower(test.Subject);
        return Matches(_words.Key(subject), test.Pattern, subject, test.Negated ? FloorLeaves.NotEqual : FloorLeaves.Equal);
    }

    public LoweredValue VisitCoercion(HirCoercion coerce) => Converted(coerce.Value, TypeOf(coerce));

    /// <summary>A path read as a value names a variant, as in `Color::Red`; the checker lets through no other.</summary>
    public LoweredValue VisitPath(HirPath path) => Temporary(path);

    /// <summary>
    /// A call that builds a variant, as `Option&lt;Int&gt;::Some(5)` does, is written like any variant, and `xs.len()` is
    /// one load of the live length of xs, a word.
    /// </summary>
    public LoweredValue VisitCall(HirCall invocation) =>
        _program.Read(invocation.Builds) is not null ? Temporary(invocation)
        : _program.Read(invocation.Length) is { } measured ? Length(measured)
        : Call(invocation, null);

    /// <summary>The live length of <paramref name="measured"/>, a list, loaded into a word.</summary>
    private LoweredValue Length(HirExpression measured)
    {
        var list = Lower(measured);
        var length = ListLength.Of(_words.Place(list), (BoundedLayout)_layouts.Of(list.Stored));
        return _builder.Word(_builder.Load(length.Place, length.Kind));
    }

    /// <summary>
    /// An `if` whose value is used: each branch writes its value into one slot, which the `if` answers. A written
    /// operator's `if`, as `a &amp;&amp; b`, lowers the same, so a branch it skips never runs.
    /// </summary>
    public LoweredValue VisitIf(HirIf conditional) => Answered(conditional, each => Branch(conditional, each));

    /// <summary>A `match` whose value is used: each arm writes its value into one slot, which the match answers.</summary>
    public LoweredValue VisitMatch(HirMatch match) => Answered(match, each => Match(match, each));

    /// <summary>
    /// The slot <paramref name="branching"/>, an `if` or a `match`, answers: <paramref name="run"/> hands each block
    /// that may run to the writer of its value there.
    /// </summary>
    private LoweredValue Answered(HirExpression branching, Action<Action<HirBlock>> run)
    {
        var type = TypeOf(branching);
        var result = IrPlace.Of(_builder.NewSlot(type, null));
        run(block =>
        {
            LowerStatements(block.Statements);
            WriteInto(result, type, block.Tail!);
        });
        return new LoweredValue.Placed(result, type);
    }

    /// <summary>
    /// A field read is its record's place plus the field's offset. A data value's field lies in the payload of the one
    /// variant the checker found it can be there.
    /// </summary>
    public LoweredValue VisitField(HirField field)
    {
        var record = Lower(field.Target);
        if (_program.Read(field.Through) is { } through)
        {
            record = Payload(_words.Place(record), (DataType)record.Stored, (RecordType)_names.Concrete(through.Type));
        }

        var layout = ((RecordLayout)_layouts.Of(record.Stored)).Field(field.Name.Text);
        return new LoweredValue.Placed(_words.Place(record).Plus(layout.Offset), layout.Type);
    }

    /// <summary>The payload of the data value of <paramref name="type"/> at <paramref name="data"/>, which is <paramref name="variant"/>: its record.</summary>
    private LoweredValue.Placed Payload(IrPlace data, DataType type, RecordType variant) =>
        new(data.Plus(((DataLayout)_layouts.Of(type)).PayloadOffset), variant);

    public LoweredValue VisitIndex(HirIndex index) =>
        Element(index, (at, length) => new IrCheckRead(at, length.Place, length.Kind));

    public LoweredValue VisitApply(HirApply application) => _builder.Word(Operate(application, null));

    /// <summary>
    /// The leaf's arguments lower in order, the operands as they stand in the source, then the leaf the checker resolved
    /// lowers over their words, into <paramref name="into"/> when it may write there.
    /// </summary>
    private IrSlot Operate(HirApply application, IrSlot? into)
    {
        var resolved = _program.Read(application.Resolved)!;
        return LeafLowering.Lower(_builder, application, resolved, Arguments(resolved), into);
    }

    /// <summary>The words of a resolved leaf's arguments, each lowered in order.</summary>
    private List<IrOperand> Arguments(ResolvedOperator resolved) =>
        [.. resolved.Arguments.Select(argument => _words.AsWord(Lower(argument)))];

    /// <summary>
    /// The test a branch takes on <paramref name="condition"/>: a comparison's own leaf over its words, or an `is` test
    /// the compiler leaves to run time, each of which writes no word; or else whether the condition's word is not 0.
    /// </summary>
    private IrCompare BranchTest(HirExpression condition)
    {
        if (condition is HirApply application && _program.Read(application.Resolved) is { } resolved && FloorLeaves.Compares(resolved.Leaf))
        {
            return LeafLowering.Compare(_builder, application, resolved, Arguments(resolved));
        }

        if (condition is HirTypeTest test && _program.Decides(test, TypeOf(test.Subject)) is null)
        {
            return Tested(test);
        }

        return new IrCompare(FloorLeaves.NotEqual, _words.AsWord(Lower(condition)), new IrOperand.Constant(0));
    }

    /// <summary>A word that holds whether <paramref name="test"/> holds, for a test whose answer is a value.</summary>
    private IrSlot Holds(IrCompare test)
    {
        var holds = _builder.NewWord();
        _builder.Emit(new IrLeaf(test.Leaf, _builder.WordType, holds, [test.Left, test.Right]));
        return holds;
    }

    /// <summary>The value of <paramref name="expression"/>, lowered by its kind into a new place when it needs one.</summary>
    private LoweredValue Lower(HirExpression expression) => expression.Accept(this);

    /// <summary>
    /// <paramref name="expression"/> lowered, an operator's leaf into <paramref name="into"/> when it may write there.
    /// </summary>
    private LoweredValue LowerWritingLeafInto(HirExpression expression, IrSlot? into) =>
        expression is HirApply application
            ? _builder.Word(Operate(application, into))
            : Lower(expression);

    /// <summary>
    /// <paramref name="expression"/> lowered and converted to <paramref name="type"/>, an operator's leaf into
    /// <paramref name="into"/> when it may write there.
    /// </summary>
    private LoweredValue Converted(HirExpression expression, CkType type, IrSlot? into = null) =>
        _words.Convert(expression, LowerWritingLeafInto(expression, into), TypeOf(expression), type);

    /// <summary>The slot a leaf may write a value of <paramref name="type"/> into at <paramref name="target"/>: a word's.</summary>
    private IrSlot? Into(IrPlace target, CkType type) => target.IsSlot && type == _builder.WordType ? target.Slot : null;

    /// <summary>
    /// The record of the variant <paramref name="node"/> builds or matches, in the instance of its function open now: a
    /// variant of `Option&lt;T&gt;` is the variant of the same name of the concrete instance, as of `Option&lt;i64&gt;`.
    /// </summary>
    private RecordType Variant(CheckedRecord variant) => (RecordType)_names.Concrete(variant.Type);

    /// <summary>The type the checker gave <paramref name="expression"/>, in the instance of its function open now.</summary>
    private CkType TypeOf(HirExpression expression) => _names.Concrete(_program.TypeOf(expression));

    /// <summary>The type <paramref name="declaration"/> stores, in the instance of its function open now.</summary>
    private CkType StoredOf(HirNode declaration) => _names.Concrete(_program.StoredOf(declaration));

    /// <summary>
    /// `xs[i]` is its list's place plus the items offset plus i times the stride, once <paramref name="check"/> has
    /// made i lawful: a read checks that i lies below the live length, and a write may append at it.
    /// </summary>
    private LoweredValue.Placed Element(HirIndex index, Func<IrOperand, ListLength, IrInstruction> check)
    {
        var list = Lower(index.Target);
        var place = _words.Place(list);
        var layout = (BoundedLayout)_layouts.Of(list.Stored);
        var at = _words.AsWord(Lower(index.Index));
        _builder.Emit(check(at, ListLength.Of(place, layout)));
        return new LoweredValue.Placed(ListLength.ElementAt(place, layout, at), ((ListType)list.Stored).Element);
    }

    /// <summary>A literal or a variant read as a value is written into a temporary of the type its slot gave it.</summary>
    private LoweredValue Temporary(HirExpression literal)
    {
        var type = TypeOf(literal);
        var slot = _builder.NewSlot(type, null);
        WriteInto(IrPlace.Of(slot), type, literal);
        return new LoweredValue.Placed(IrPlace.Of(slot), type);
    }

    /// <summary>
    /// Writes a value straight into its destination. A record literal writes each field at its offset, a variant its
    /// tag and then its fields at the offset of the variant, a list literal its length and then each element; a string
    /// literal is a list literal whose elements are its bytes. A call that returns a record or a list writes into the
    /// destination itself. Any other expression is lowered, converted to the destination's type, and stored; a leaf
    /// writes a word-typed slot itself.
    /// </summary>
    private void WriteInto(IrPlace target, CkType type, HirExpression value)
    {
        var literal = value;
        if (_program.Built(literal) is { } built)
        {
            WriteVariant(target, (DataType)type, literal, built);
        }
        else if (literal is HirRecord record)
        {
            WriteRecord(target, (RecordType)type, record);
        }
        else if (literal is HirList or HirString)
        {
            WriteList(target, (ListType)type, literal);
        }
        else if (literal is HirCollect comprehension)
        {
            Comprehend(target, (ListType)type, comprehension);
        }
        else if (!_layouts.IsScalar(type) && literal is HirCall call)
        {
            Call(call, new LoweredValue.Placed(target, type));
        }
        else
        {
            _words.Store(target, type, Converted(value, type, Into(target, type)));
        }
    }

    /// <summary>
    /// The tag of the variant <paramref name="variant"/> builds, then its fields when it writes any: a record literal's
    /// each at its offset, or the one value of a call such as `Some(5)`.
    /// </summary>
    private void WriteVariant(IrPlace target, DataType type, HirExpression variant, CheckedRecord built)
    {
        var layout = (DataLayout)_layouts.Of(type);
        var record = Variant(built);
        var tag = new IrScalar(layout.TagWidth, Signed: false);
        _builder.Emit(new IrStore(target.Plus(DataLayout.TagOffset), new IrOperand.Constant(layout.Tag(record)), tag));
        var payload = Payload(target, type, record).Place;
        if (variant is HirRecord literal)
        {
            WriteRecord(payload, record, literal);
        }
        else if (variant is HirCall { Arguments: [var value] })
        {
            var field = ((RecordLayout)_layouts.Of(record)).Fields[0];
            WriteInto(payload.Plus(field.Offset), field.Type, value);
        }
    }

    private void WriteRecord(IrPlace target, RecordType type, HirRecord record)
    {
        var layout = (RecordLayout)_layouts.Of(type);
        foreach (var init in record.Fields)
        {
            var field = layout.Field(init.Name.Text);
            WriteInto(target.Plus(field.Offset), field.Type, init.Value);
        }
    }

    /// <summary>The length, then each element at its offset. A string literal's elements are its bytes.</summary>
    private void WriteList(IrPlace target, ListType type, HirExpression literal)
    {
        var layout = (BoundedLayout)_layouts.Of(type);
        if (literal is HirList list)
        {
            WriteLength(target, layout, list.Elements.Count);
            foreach (var (element, index) in list.Elements.Select((element, index) => (element, index)))
            {
                WriteInto(target.Plus(layout.ElementOffset(index)), type.Element, element);
            }

            return;
        }

        var bytes = _program.Read(((HirString)literal).Bytes)!;
        var kind = _words.Scalar(type.Element);
        WriteLength(target, layout, bytes.Length);
        foreach (var (value, index) in bytes.Select((value, index) => (value, index)))
        {
            _builder.Emit(new IrStore(target.Plus(layout.ElementOffset(index)), new IrOperand.Constant(value), kind));
        }
    }

    private void WriteLength(IrPlace target, BoundedLayout layout, int count)
    {
        var length = ListLength.Of(target, layout);
        _builder.Emit(new IrStore(length.Place, new IrOperand.Constant(count), length.Kind));
    }

    /// <summary>
    /// Grows the live length of the list of <paramref name="type"/> at <paramref name="list"/> by one, raising when it
    /// is full, and answers where the new element lies.
    /// </summary>
    private IrPlace Grow(IrPlace list, ListType type)
    {
        var layout = (BoundedLayout)_layouts.Of(type);
        var length = ListLength.Of(list, layout);
        var at = _builder.Load(length.Place, length.Kind);
        _builder.Emit(new IrReserveWrite(at, length.Place, length.Kind, length.Capacity));
        return ListLength.ElementAt(list, layout, at);
    }

    /// <summary>
    /// A block whose value is unused, a loop body, a branch or an arm: its statements, the `if` or the `match` that
    /// may end it among them.
    /// </summary>
    private void Valueless(HirBlock block) => LowerStatements(block.Statements);

    private void Valueless(HirIf conditional) => Branch(conditional, Valueless);

    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>: an
    /// `if`, or a comprehension's filter. The condition lowers to a test, an <see cref="IrBranch"/> goes to one block
    /// per branch, and each branch jumps to the join. A condition the compiler knows takes its branch at compile time,
    /// and the other branch lowers to nothing, though a decided `is` test's subject still does its work.
    /// </summary>
    private void Branch(HirIf choice, Action<HirBlock> each)
    {
        if (Picked(choice, out var taken))
        {
            if (taken is not null)
            {
                Take(taken, each);
            }

            return;
        }

        var start = _builder.NewLabel(ThenLabel);
        var join = _builder.NewLabel(JoinLabel);
        var other = choice.Otherwise is null ? join : _builder.NewLabel(ElseLabel);
        Jump(choice.Condition, start, other);
        Arm(start, join, () => Take(choice.Then, each));
        if (choice.Otherwise is { } otherwise)
        {
            Arm(other, join, () => Take(otherwise, each));
        }

        _builder.Start(join);
    }

    /// <summary>
    /// Whether the condition of <paramref name="choice"/> is known, with the branch it takes, null for none, in
    /// <paramref name="taken"/>. A decided `is` test's subject still does its work, lowered here.
    /// </summary>
    private bool Picked(HirIf choice, out HirBlock? taken)
    {
        if (!_program.Picks(choice, out taken, out var decided, TypeOf))
        {
            return false;
        }

        if (decided is not null)
        {
            Decided(decided);
        }

        return true;
    }

    /// <summary>
    /// Seals the block on <paramref name="condition"/>: to <paramref name="yes"/> when it holds, to <paramref name="no"/>
    /// when it does not. A written operator's `if`, as `a &amp;&amp; b`, branches on its own condition, and each of its
    /// branches jumps on its tail: `true` or `false` straight to its label, an operand by its own test. So the operator
    /// builds no Bool to test again, and an operand runs only when its branch does.
    /// </summary>
    private void Jump(HirExpression condition, IrLabel yes, IrLabel no)
    {
        if (condition is not HirIf { Operator: true } written)
        {
            _builder.Seal(new IrBranch(BranchTest(condition), yes, no));
            return;
        }

        if (Picked(written, out var taken))
        {
            JumpOn(taken!.Tail!, yes, no);
            return;
        }

        var then = _builder.NewLabel(ThenLabel);
        var other = _builder.NewLabel(ElseLabel);
        Jump(written.Condition, then, other);
        _builder.Start(then);
        JumpOn(written.Then.Tail!, yes, no);
        _builder.Start(other);
        JumpOn(written.Otherwise!.Tail!, yes, no);
    }

    /// <summary>A branch of a written operator's `if` whose <paramref name="tail"/> is `true` or `false` jumps to its label; else it tests the tail.</summary>
    private void JumpOn(HirExpression tail, IrLabel yes, IrLabel no)
    {
        if (tail is HirBool known)
        {
            _builder.Seal(new IrJump(known.Value ? yes : no));
        }
        else
        {
            Jump(tail, yes, no);
        }
    }

    /// <summary>A block of IR at <paramref name="label"/> that runs <paramref name="body"/>, a branch or an arm, and jumps to the join.</summary>
    private void Arm(IrLabel label, IrLabel join, Action body)
    {
        _builder.Start(label);
        body();
        _builder.Seal(new IrJump(join));
    }

    /// <summary>A branch. The next `if` of a chain writes the value slot of the first, so a chain costs one slot.</summary>
    private void Take(HirBlock branch, Action<HirBlock> each)
    {
        if (branch is { Statements.Count: 0, Tail: HirIf { Operator: false } chained })
        {
            Branch(chained, each);
        }
        else if (branch is { Statements: [HirYield { Value: HirIf { Operator: false } yielded }], Tail: null })
        {
            Branch(yielded, each);
        }
        else
        {
            each(branch);
        }
    }

    /// <summary>
    /// Runs the arm of <paramref name="match"/> that matches its subject, handing its body to <paramref name="each"/>.
    /// The subject lowers once. Each arm but the last tests its tag or its number and goes to its body or to the next
    /// test; the last arm needs no test, since the match is exhaustive. The key loads at the first test, so a match of
    /// one arm, the only kind a record or list subject has, loads none. Each body jumps to the join. A subject the
    /// compiler knows, or a type match in a specialisation, takes its arm at compile time, and every other arm lowers
    /// to nothing. So does an arm whose `where` fails in the specialisation open now, and an arm whose case a live arm
    /// before it takes.
    /// </summary>
    private void Match(HirMatch match, Action<HirBlock> each)
    {
        var subject = Lower(match.Subject);
        if (_program.Picks(match, out var taken, TypeOf(match.Subject), _names.Concrete))
        {
            Enter(taken!, subject, each);
            return;
        }

        IrOperand? key = null;
        var join = _builder.NewLabel(MatchJoinLabel);
        var arms = match.Arms.Any(arm => arm.Where is not null) ? Live(match) : match.Arms;
        foreach (var arm in arms.SkipLast(1))
        {
            var start = _builder.NewLabel(ArmLabel);
            var next = _builder.NewLabel(NextArmLabel);
            _builder.Seal(new IrBranch(Matches(key ??= _words.Key(subject), arm.Pattern, subject, FloorLeaves.Equal), start, next));
            Arm(start, join, () => Enter(arm, subject, each));
            _builder.Start(next);
        }

        Enter(arms[^1], subject, each);
        _builder.Seal(new IrJump(join));
        _builder.Start(join);
    }

    /// <summary>
    /// The arms of <paramref name="match"/> that run in the specialisation open now: each whose `where` holds there, and
    /// none whose case a live arm before it already takes.
    /// </summary>
    private List<HirMatchArm> Live(HirMatch match)
    {
        var live = new List<HirMatchArm>();
        foreach (var arm in match.Arms)
        {
            if (_program.Lives(arm, _names.Concrete) == true && !live.Any(earlier => _program.Covers(earlier.Pattern, arm.Pattern)))
            {
                live.Add(arm);
            }
        }

        return live;
    }

    /// <summary>
    /// Whether <paramref name="leaf"/> holds of <paramref name="key"/>, the key of <paramref name="subject"/>, and the
    /// key <paramref name="pattern"/> tests for: the one test of a match arm and of an `is` test, which tests with
    /// <see cref="FloorLeaves.NotEqual"/> when `not` negates it.
    /// </summary>
    private IrCompare Matches(IrOperand key, HirPattern pattern, LoweredValue subject, FloorLeaf leaf) =>
        new(leaf, key, IrOperand.Constant.Of(Case(pattern, subject)));

    /// <summary>The key an arm tests for: its variant's tag, or its number.</summary>
    private Int128 Case(HirPattern pattern, LoweredValue subject) =>
        _program.Read(pattern.Variant) is { } variant
            ? ((DataLayout)_layouts.Of(subject.Stored)).Tag(Variant(variant))
            : ((HirLiteralPattern)pattern).Literal.Known;

    /// <summary>
    /// An arm that runs: each name its pattern binds, bound like a lambda's parameter to its part of the subject, then
    /// its body. A variant's record is the payload, and each of its values lies at its field there; a binding with its
    /// type is that record, or else the whole subject; `_` binds nothing.
    /// </summary>
    private void Enter(HirMatchArm arm, LoweredValue subject, Action<HirBlock> each)
    {
        var pattern = arm.Pattern;
        var matched = subject;
        if (_program.Read(pattern.Variant) is { } variant)
        {
            var payload = Payload(_words.Place(subject), (DataType)subject.Stored, Variant(variant));
            matched = payload;
            var record = (RecordLayout)_layouts.Of(payload.Stored);
            var values = (pattern as HirVariantPattern)?.Values;
            foreach (var value in values?.Parameters ?? [])
            {
                var field = values!.Open.Is(Syntax.OpenParen) ? record.Fields[0] : record.Field(value.Name.Text);
                BindAndWrite((value, value.Name), new LoweredValue.Placed(payload.Place.Plus(field.Offset), field.Type));
            }
        }

        if (pattern is HirBindingPattern binding)
        {
            BindAndWrite((binding, binding.Name), matched);
        }

        each(arm.Body);
    }

    /// <summary><paramref name="parameter"/> bound in this scope to <paramref name="value"/> and written, unless it is `_`.</summary>
    private void BindAndWrite((HirNode Declaration, Token Name) parameter, LoweredValue value)
    {
        if (!parameter.Name.Is(Syntax.Discard))
        {
            BindAndWrite([parameter], [value]);
        }
    }

    /// <summary>
    /// Writes <paramref name="comprehension"/> into <paramref name="target"/>, a list of <paramref name="type"/>: its
    /// length is zero, and each iteration its filter keeps runs the body's statements and appends its value. The
    /// capacity holds every iteration, as the checker made sure.
    /// </summary>
    private void Comprehend(IrPlace target, ListType type, HirCollect comprehension)
    {
        WriteLength(target, (BoundedLayout)_layouts.Of(type), 0);
        var loop = comprehension.Loop;
        Over((HirOver)loop.Head, () =>
        {
            void Yield(HirBlock body)
            {
                var (statements, value) = body.Statements is [.., HirYield yield]
                    ? (body.Statements.Take(body.Statements.Count - 1), yield.Value!)
                    : (body.Statements, body.Tail!);
                LowerStatements(statements);
                WriteInto(Grow(target, type), type.Element, value);
            }

            if (loop.Body.Statements is [HirIfStatement { Ends: true } filter])
            {
                Branch(filter.If, Yield);
            }
            else
            {
                Take(loop.Body, Yield);
            }
        });
    }

    /// <summary>
    /// The loop of a `for` clause: its variables, how it goes on, and the element of each iteration. Each iteration
    /// first copies its element, and the counter as its index, into the loop's variables.
    /// </summary>
    private void Over(HirOver clause, Action body)
    {
        var (goesOn, element) = TypeOf(clause.Iterable) is ListType list
            ? OverList(clause.Iterable, list)
            : OverRange(_program.Read(clause.Most)!.Value);
        var value = Declare(clause.Value);
        var index = clause.Index is { } variable ? Declare(variable) : null;
        Loop((counter, yes, no) =>
        {
            var test = goesOn(counter);
            _builder.Seal(new IrBranch(test, yes, no));
            return test;
        }, null, counter =>
        {
            _words.Store(value.Place, value.Stored, element(counter));
            if (index is not null)
            {
                _words.Store(index.Place, index.Stored, _builder.Word(counter));
            }
        }, body);
    }

    /// <summary>Over a known <paramref name="count"/>: the loop goes on below it, and the element is the counter.</summary>
    private (Func<IrOperand, IrCompare> GoesOn, Func<IrOperand, LoweredValue> Element) OverRange(Int128 count) =>
        (counter => new IrCompare(FloorLeaves.SignedLess, counter, IrOperand.Constant.Of(count)), counter => _builder.Word(counter));

    /// <summary>Over a list: the loop goes on below the live length, and the element lies at the counter.</summary>
    private (Func<IrOperand, IrCompare> GoesOn, Func<IrOperand, LoweredValue> Element) OverList(HirExpression iterable, ListType list)
    {
        var source = _words.Place(Lower(iterable));
        var layout = (BoundedLayout)_layouts.Of(list);
        var length = ListLength.Of(source, layout);
        return (counter => new IrCompare(FloorLeaves.SignedLess, counter, _builder.Load(length.Place, length.Kind)),
            counter => new LoweredValue.Placed(ListLength.ElementAt(source, layout, counter), list.Element));
    }

    /// <summary>A loop variable takes a slot of its own.</summary>
    private LoweredValue.Placed Declare(HirLoopVariable variable)
    {
        var type = StoredOf(variable);
        return _names.Bind(variable, new LoweredValue.Placed(IrPlace.Of(_builder.NewSlot(type, _names.Name(variable, variable.Name))), type));
    }

    /// <summary>
    /// Every loop has one shape: <paramref name="head"/> seals its head on the counter, to its first label to go on into
    /// the loop and its second to its exit, and answers the test of the counter it sealed on, or null when it jumped on a
    /// condition. A <paramref name="bound"/> guards the iteration past it, <paramref name="enter"/> starts an iteration
    /// before the counter counts it, and <paramref name="body"/> runs it. The raise of an exceeded bound comes after the body, so the guard falls through
    /// into the body. Only the loop writes its counter, so when the last test before the body found the counter below a
    /// word, the counter plus one fits a word, and its sum is not checked.
    /// </summary>
    private void Loop(Func<IrOperand, IrLabel, IrLabel, IrCompare?> head, Int128? bound, Action<IrOperand> enter, Action body)
    {
        var top = _builder.NewLabel(LoopHead);
        var start = _builder.NewLabel(LoopBody);
        var exit = _builder.NewLabel(LoopExit);
        (Int128 Most, IrLabel Guard, IrLabel Exceeded)? guarded =
            bound is { } most ? (most, _builder.NewLabel(LoopGuard), _builder.NewLabel(LoopExceeded)) : null;

        var counter = new IrOperand.InSlot(_builder.NewWord());
        _builder.Emit(new IrStore(IrPlace.Of(counter.Slot), new IrOperand.Constant(0), _words.Scalar(_builder.WordType)));
        _builder.Seal(new IrJump(top));

        _builder.Start(top);
        var entered = head(counter, guarded?.Guard ?? start, exit);

        if (guarded is { } guard)
        {
            entered = new IrCompare(FloorLeaves.SignedLess, counter, IrOperand.Constant.Of(guard.Most));
            _builder.Start(guard.Guard);
            _builder.Seal(new IrBranch(entered, start, guard.Exceeded));
        }

        _builder.Start(start);
        enter(counter);
        _builder.Emit(new IrLeaf(FloorLeaves.Add, _builder.WordType, counter.Slot, [counter, new IrOperand.Constant(1)])
        {
            Fits = entered?.Leaf == FloorLeaves.SignedLess && entered.Left == counter,
        });
        body();
        _builder.Seal(new IrJump(top));

        if (guarded is { } raised)
        {
            _builder.Start(raised.Exceeded);
            _builder.Seal(new IrRaise(IrRaiseKind.IterationBoundExceeded));
        }

        _builder.Start(exit);
    }

    /// <summary>
    /// A body, its <paramref name="statements"/> and then its <paramref name="tail"/> written into
    /// <paramref name="result"/>, which it answers. A record or list tail that names a local `let` among
    /// <paramref name="statements"/> is never written: that local is the destination from its `let` on. A lambda's tail
    /// may name a local of the function it was written in, which is written like any other value.
    /// </summary>
    private LoweredValue.Placed WriteBodyInto(IReadOnlyList<HirStatement> statements, HirExpression tail, LoweredValue.Placed result)
    {
        var named = _layouts.IsScalar(result.Stored) ? null : Named.Let(Named.Of(tail, _program.Phase));
        var local = named is not null && statements.Contains(named) ? named : null;
        if (local is not null)
        {
            _results[local] = result;
        }

        LowerStatements(statements);
        if (local is null)
        {
            WriteInto(result.Place, result.Stored, tail);
        }

        return result;
    }

    /// <summary>
    /// A call, `keep(n)`, a call to a parameter of type `Fn`, or `t.area()`, a method a guard gives, which reaches the
    /// impl at the concrete type its receiver has in the specialisation open now.
    /// </summary>
    private LoweredValue Call(HirCall call, LoweredValue.Placed? destination) =>
        _program.Calls.Deferred(call) is not { } deferred ? Call(_program.Calls.Site(call), destination)
        : deferred.Applied is { } applied ? Apply(call, applied, destination)
        : Call(_program.Calls.Site(call, TypeOf(deferred.Given!.Arguments[0])), destination);

    /// <summary>
    /// A call whose record or list result has a <paramref name="destination"/> writes there. An inlined or wrapped call
    /// binds every argument before any parameter, so an argument that calls the same callee binds its own.
    /// </summary>
    private LoweredValue Call(CallSite site, LoweredValue.Placed? destination)
    {
        var decision = _flow[site];
        var callee = site.Callee;
        if (decision.Folds is { } value)
        {
            return _builder.Word(IrOperand.Constant.Of(value));
        }

        if (decision.Kind == CallKind.Substitute)
        {
            return Substitute(site, decision.Slots, destination);
        }

        var types = Instance(site);
        var result = Result(Substitution.Of(_program.Read(callee.Signature.Result)!, callee, types), destination);
        var arguments = callee.Signature.Parameters.Parameters.Zip(site.Arguments).ToList();
        var values = arguments.Where(pair => !IsFn(pair.First)).ToList();
        IReadOnlyList<CkType> stored = [.. values.Select(pair => Substitution.Of(_program.StoredOf(pair.First), callee, types))];
        var binding = new CallBinding(types, [.. values.Zip(stored, (pair, type) => Converted(pair.Second, type))],
            result, [.. arguments.Where(pair => IsFn(pair.First)).Select(pair => Passed(pair.Second))]);
        return decision.Kind == CallKind.Wrap ? Wrap(site, binding, stored) : Inline(callee, binding);
    }

    /// <summary>
    /// What <paramref name="argument"/> passes to a parameter of type `Fn`: a lambda written here, in the instance of
    /// its function open now, a function by its name, or what the parameter of type `Fn` it names binds, passed on.
    /// </summary>
    private FnBinding Passed(HirExpression argument)
    {
        if (argument is HirLambda lambda)
        {
            return Closure.Written(lambda, _symbol, _names.Instance(lambda));
        }

        var named = Named.Of(argument, _program.Phase);
        if (Named.Function(named) is { } function)
        {
            return new PassedFunction(function);
        }

        var meaning = _names.Of(Named.Local(named)!);
        return meaning.Passed ?? Passed(meaning.Argument!);
    }

    /// <summary>
    /// `keep(n)`, which applies <paramref name="applied"/>: a call to the function bound to keep, at the site flow
    /// decided for that function, or else the body of the lambda bound to keep, which lowers here.
    /// </summary>
    private LoweredValue Apply(HirCall call, HirValueParameter applied, LoweredValue.Placed? destination)
    {
        var passed = Passed(call.Callee);
        return passed is PassedFunction named
            ? Call(_program.Calls.Site(call, named.Function), destination)
            : Apply(call, applied, (Closure)passed, destination);
    }

    /// <summary>
    /// `keep(n)`, which lowers the body of <paramref name="closure"/> here. Each argument lowers first and binds its
    /// parameter of the lambda the way an inlined callee's does, named after the function the lambda was written in,
    /// as in `main_n`. Every other name the body reads means what it means where the lambda was written, whose function
    /// is still open.
    /// </summary>
    private LoweredValue Apply(HirCall call, HirValueParameter applied, Closure closure, LoweredValue.Placed? destination)
    {
        var fn = (FnType)StoredOf(applied);
        var arguments = call.Arguments.Zip(fn.Parameters, (argument, type) => Converted(argument, type)).ToList();
        BindAndWrite(closure.Lambda.Parameters.Select(parameter => ((HirNode)parameter, parameter.Name)), arguments);
        return Answer(closure.Lambda.Body.Statements, closure.Lambda.Body.Tail!, fn.Result, destination);
    }

    /// <summary>
    /// What a body answers at a call: a scalar its tail computes after its <paramref name="statements"/>, or a record or
    /// list written into the caller's <paramref name="destination"/>, or else a slot of <paramref name="returns"/>.
    /// </summary>
    private LoweredValue Answer(IReadOnlyList<HirStatement> statements, HirExpression tail, CkType returns, LoweredValue.Placed? destination)
    {
        if (!_layouts.IsScalar(returns))
        {
            return WriteBodyInto(statements, tail, Result(returns, destination));
        }

        LowerStatements(statements);
        return Converted(tail, returns);
    }

    /// <summary>
    /// The leaf's expression at the call, its callee open one deeper, each parameter it reads lowering its argument
    /// there, which reads the caller's names, open as they were. A parameter in <paramref name="slots"/> is bound once,
    /// at the call, as in `double_x`.
    /// </summary>
    private LoweredValue Substitute(CallSite site, IReadOnlySet<HirValueParameter> slots, LoweredValue.Placed? destination)
    {
        var callee = site.Callee;
        return _names.Open(callee, Instance(site), () =>
        {
            foreach (var (parameter, argument) in callee.Signature.Parameters.Parameters.Zip(site.Arguments))
            {
                if (slots.Contains(parameter))
                {
                    BindAndWrite([(parameter, parameter.Name)], [Converted(argument, StoredOf(parameter))]);
                }
                else
                {
                    _names.Substitute(parameter, argument);
                }
            }

            return Answer(callee.Body!.Statements, callee.Body.Tail!, _names.Concrete(_program.Read(callee.Signature.Result)!), destination);
        });
    }

    /// <summary>
    /// Each of <paramref name="parameters"/> bound in the instance of its function open now to its argument, and then
    /// each scalar argument written into its parameter's slot. Writing one before all are bound would renumber the word
    /// slots, since a store can load its argument into a new word.
    /// </summary>
    private void BindAndWrite(IEnumerable<(HirNode Declaration, Token Name)> parameters, IReadOnlyList<LoweredValue> arguments) =>
        WriteScalars(Bind(parameters, arguments), arguments);

    /// <summary>
    /// Where a call's result goes: a word for a scalar, which a wrapped callee returns in a register; for a record or
    /// list the caller's <paramref name="destination"/>, or else a slot of the result's type.
    /// </summary>
    private LoweredValue.Placed Result(CkType returns, LoweredValue.Placed? destination) =>
        _layouts.IsScalar(returns)
            ? new LoweredValue.Placed(IrPlace.Of(_builder.NewWord()), _builder.WordType)
            : destination ?? new LoweredValue.Placed(IrPlace.Of(_builder.NewSlot(returns, null)), returns);

    /// <summary>
    /// <paramref name="parameter"/> bound: a record or list to the place of its <paramref name="argument"/>, never
    /// copied, and a scalar to a slot of its own.
    /// </summary>
    private LoweredValue.Placed Parameter((HirNode Declaration, Token Name) parameter, LoweredValue? argument)
    {
        var type = StoredOf(parameter.Declaration);
        var place = argument is { } bound && !_layouts.IsScalar(type)
            ? _words.Place(bound)
            : IrPlace.Of(_builder.NewSlot(type, _names.Name(parameter.Declaration, parameter.Name)));
        return new LoweredValue.Placed(place, type);
    }

    /// <summary>The callee's body at the call, its tail written into the result's destination.</summary>
    private LoweredValue Inline(HirFn callee, CallBinding binding) =>
        _names.Open(callee, binding.Types, () =>
        {
            WriteScalars(BindSignature(callee, binding), binding.Parameters);
            return WriteBodyInto(callee.Body!.Statements, callee.Body.Tail!, binding.Result);
        });

    /// <summary>
    /// A call into the specialization of this binding, its scalars written into the specialization's parameter slots,
    /// each of the type in <paramref name="stored"/>. A record or list result the specialization writes into the
    /// destination itself.
    /// </summary>
    private LoweredValue Wrap(CallSite site, CallBinding binding, IReadOnlyList<CkType> stored)
    {
        var function = _specializations.Enter(site, binding);
        WriteScalars(function.Parameters.Zip(stored, (place, type) => new LoweredValue.Placed(place, type)), binding.Parameters);
        var after = _builder.NewLabel(CallReturn);
        _builder.Seal(new IrCall(function.Symbol, _layouts.IsScalar(binding.Result.Stored) ? binding.Result.Place.Slot : null, after));
        _builder.Start(after);
        return binding.Result;
    }

    /// <summary>The concrete type <paramref name="site"/> pins each type parameter of its callee to, none for a function without generics.</summary>
    private IReadOnlyList<CkType> Instance(CallSite site) => [.. site.Types.Select(_names.Concrete)];

    /// <summary>Each scalar argument written into its parameter's slot; a record or list parameter is its argument's place.</summary>
    private void WriteScalars(IEnumerable<LoweredValue.Placed> parameters, IEnumerable<LoweredValue> arguments)
    {
        foreach (var (parameter, argument) in parameters.Zip(arguments).Where(pair => _layouts.IsScalar(pair.First.Stored)))
        {
            _words.Store(parameter.Place, parameter.Stored, argument);
        }
    }

    /// <summary>
    /// Each statement, every temporary it made dying at its end; an `if` or a `match` the source writes as the tail of
    /// its block ends the block rather than standing as a statement of it, so the statement around the block releases its
    /// temporaries.
    /// </summary>
    private void LowerStatements(IEnumerable<HirStatement> statements)
    {
        foreach (var statement in statements)
        {
            if (statement is HirIfStatement { Ends: true } or HirMatchStatement { Ends: true })
            {
                statement.Accept(this);
                continue;
            }

            var mark = _builder.Mark;
            statement.Accept(this);
            _builder.Release(mark);
        }
    }
}
