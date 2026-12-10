using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves every name of a body, or of a value a constant or an attribute holds, as the checker scopes it today. A
/// body's statements share the scope of its parameters. Every other block opens a scope, and so does a lambda, a loop's
/// variables and a match arm's pattern. A `let` binds its name after its value, so `let x: Int = x + 1;` reads the `x`
/// before it. A constant is in no scope yet. A bare name that a variant also bears is open: only the type expected where it is written settles it. A field
/// or a method on a value and every case a pattern names bare are open too.
/// </summary>
public sealed class BodyNames : IHirStatementVisitor<bool>, IHirExpressionVisitor<Symbol?>, IHirLoopHeadVisitor<bool>, IHirPatternVisitor<bool>
{
    /// <summary>What a refusal of a lambda's parameter names the lambda.</summary>
    private const string LambdaOwner = "this lambda";

    private readonly ResolverState _state;
    private readonly TypeNames _types;
    private readonly PathNames _paths;

    /// <summary>The file whose bodies it resolves.</summary>
    private readonly HirFile _reader;
    private Scope _scope;

    /// <summary>The declaration whose code is read, which owns each local it declares; null between declarations.</summary>
    private OwnerSymbol? _owner;

    /// <summary>The outermost scope of that code, inside which each of its locals is bound; null between declarations.</summary>
    private Scope? _function;

    /// <summary>The declaration whose code is read, which owns each local and lambda it declares.</summary>
    private OwnerSymbol Owner => _owner ?? throw new InvalidOperationException("the resolver reads a local outside the code of any declaration");

    /// <summary>Each lambda read now, the outermost first: the scope of its parameters, and what it captures so far.</summary>
    private readonly List<(Scope Fence, List<Symbol> Captured)> _lambdas = [];

    /// <summary>The names of the bodies of <paramref name="file"/>, whose paths name the modules of its own side.</summary>
    public BodyNames(ResolverState state, TypeNames types, HirFile file)
    {
        _state = state;
        _types = types;
        _paths = new PathNames(state, types, file);
        _reader = file;
        _scope = Scope.Root(file);
    }

    private Declarations Declarations => _state.Declarations;

    /// <summary>The body of <paramref name="function"/>, whose statements share <paramref name="scope"/>, which holds its parameters.</summary>
    public void Body(HirBlock body, Scope scope, OwnerSymbol function) => Owned(function, scope, () => Statements(body));

    /// <summary>
    /// An expression of <paramref name="owner"/> read where <paramref name="scope"/> stands, outside any body: a
    /// constant's value, or an attribute's. Its locals are bound in a scope of their own inside it.
    /// </summary>
    public void Expression(HirExpression expression, Scope scope, OwnerSymbol owner) => Owned(owner, scope.Inner(), () => expression.Accept(this));

    /// <summary>
    /// Data read where <paramref name="scope"/> stands, outside any declaration's code: a config file's value, of records,
    /// lists, variants and literals, which declares no local.
    /// </summary>
    public void Data(HirExpression data, Scope scope) => Within(scope, () => data.Accept(this));

    /// <summary>Runs <paramref name="resolve"/> in <paramref name="scope"/>, the outermost scope of the code of <paramref name="owner"/>.</summary>
    private void Owned<T>(OwnerSymbol owner, Scope scope, Func<T> resolve)
    {
        (_owner, _function) = (owner, scope);
        Within(scope, resolve);
        (_owner, _function) = (null, null);
    }

    public bool VisitLet(HirLet let)
    {
        var binding = let.Binding;
        if (binding.Type is { } type)
        {
            _types.Value(type, _scope, TypePlace.Setting);
        }

        binding.Value.Accept(this);
        _state.Write(binding.Owner, Owner);
        _state.Bind(_scope, binding.Span, binding.Name, _state.Write(binding.Symbol, new LocalSymbol(let)));
        return true;
    }

    public bool VisitWrite(HirWrite write)
    {
        write.Target.Accept(this);
        write.Value.Accept(this);
        return true;
    }

    public bool VisitCallStatement(HirCallStatement statement)
    {
        statement.Performed.Accept(this);
        return true;
    }

    /// <summary>`mut p with { a: x }`: the place, then each field, open where the place's type settles it, and its value; a field written twice is refused.</summary>
    public bool VisitUpdate(HirUpdate update)
    {
        update.Target.Accept(this);
        Fields(update.Fields, field => OpenField(field.Span, field.Name));
        return true;
    }

    /// <summary>
    /// Each of <paramref name="fields"/>, a literal's or a field list's: the field <paramref name="of"/> answers it writes,
    /// refused when another before it names it too, then its value.
    /// </summary>
    private void Fields(IEnumerable<HirFieldValue> fields, Func<HirFieldValue, Symbol> of)
    {
        var written = new HashSet<string>(StringComparer.Ordinal);
        foreach (var field in fields)
        {
            if (_state.Write(field.Symbol, of(field)) is not UnresolvedSymbol && !written.Add(field.Name.Text))
            {
                _state.Refusals.Field(field.Span, field.Name);
            }

            field.Value.Accept(this);
        }
    }

    /// <summary>An imperative region: the one name it may write, then its body, a block in a scope of its own.</summary>
    public bool VisitRegion(HirRegion region)
    {
        region.Limit?.Accept(this);
        return Block(region.Body);
    }

    /// <summary>A loop: its head, then its body inside the scope the head opens for its variables.</summary>
    public bool VisitLoop(HirLoop loop) => Within(_scope, () => loop.Head.Accept(this) && Block(loop.Body));

    /// <summary>`for n, i in xs`: the list is read outside the scope its variables open, and the body inside.</summary>
    public bool VisitOver(HirOver over)
    {
        over.Iterable.Accept(this);
        _scope = _scope.Inner();
        foreach (var variable in new[] { over.Value, over.Index }.OfType<HirLoopVariable>())
        {
            _state.Write(variable.Owner, Owner);
            _state.Bind(_scope, variable.Span, variable.Name, _state.Write(variable.Symbol, new LoopVariableSymbol(variable)));
        }

        return true;
    }

    public bool VisitWhile(HirWhile loop)
    {
        loop.Bound.Accept(this);
        loop.Condition.Accept(this);
        return true;
    }

    public bool VisitYield(HirYield yield)
    {
        yield.Value?.Accept(this);
        return true;
    }

    public bool VisitIfStatement(HirIfStatement statement)
    {
        statement.If.Accept(this);
        return true;
    }

    public bool VisitMatchStatement(HirMatchStatement statement)
    {
        statement.Match.Accept(this);
        return true;
    }

    public Symbol? VisitInteger(HirInteger integer) => null;

    public Symbol? VisitMarked(HirMarked marked) => null;

    public Symbol? VisitFraction(HirFraction fraction) => null;

    public Symbol? VisitString(HirString literal) => null;

    public Symbol? VisitChar(HirChar literal) => null;

    public Symbol? VisitBool(HirBool literal) => null;

    public Symbol? VisitList(HirList list)
    {
        foreach (var element in list.Elements)
        {
            element.Accept(this);
        }

        return null;
    }

    /// <summary>A record literal: its record or variant, and each field it writes of it; a field written twice is refused, and names its field still.</summary>
    public Symbol? VisitRecord(HirRecord record)
    {
        var built = _paths.Record(record, _scope);
        Fields(record.Fields, field => built.Accept(new FieldOf(_state, field)));
        return null;
    }

    /// <summary>
    /// A lambda: its parameters, each declared once, open a scope inside the one it is written in, and its body one
    /// more. It is owned by the declaration it is written in, a function, an operation, a method, an operator or a
    /// constant whose value holds it, as its parameters are, and captures each local of that declaration its body reads
    /// from outside it.
    /// </summary>
    public Symbol? VisitLambda(HirLambda lambda)
    {
        _state.Write(lambda.Owner, Owner);
        Fenced(lambda, lambda.Parameters, lambda.Body);
        return null;
    }

    /// <summary>
    /// The code of a lambda or a lambda step: its parameters open a scope inside the one it is written in, and its body
    /// one more, and it captures each local of its declaration its body reads from outside it, as each lambda around it
    /// does.
    /// </summary>
    private void Fenced(IHirFenced fenced, IReadOnlyList<HirLambdaParameter> parameters, HirBlock body)
    {
        var outer = _scope;
        _scope = outer.Inner();
        var frame = (Fence: _scope, Captured: new List<Symbol>());
        _lambdas.Add(frame);
        LambdaParameters(parameters);
        Block(body);
        _lambdas.RemoveAt(_lambdas.Count - 1);
        _state.Write(fenced.Captures, frame.Captured);
        _scope = outer;
    }

    /// <summary>The parameters of a lambda or a lambda step, each declared once in the scope open now, owned by the declaration it is written in.</summary>
    private void LambdaParameters(IReadOnlyList<HirLambdaParameter> parameters) =>
        _state.BindOnce(parameters, _scope, parameter =>
        {
            if (parameter.Type is { } type)
            {
                _types.Value(type, _scope, TypePlace.Naming);
            }

            _state.Write(parameter.Owner, Owner);
            return _state.Write(parameter.Symbol, new ParameterSymbol(parameter));
        }, parameter => _state.Refusals.Parameter(parameter, LambdaOwner));

    /// <summary>An `if`, and for an operator's `if` the operator it stands for.</summary>
    public Symbol? VisitIf(HirIf conditional)
    {
        if (conditional.Infix is { } infix)
        {
            _state.Write(conditional.Declaration, Declarations.Operator([conditional.Word], infix));
        }

        conditional.Condition.Accept(this);
        Block(conditional.Then);
        if (conditional.Otherwise is { } otherwise)
        {
            Block(otherwise);
        }

        return null;
    }

    /// <summary>A match: its subject, then each arm, whose pattern binds in a scope of its own around its `where` and body.</summary>
    public Symbol? VisitMatch(HirMatch match)
    {
        match.Subject.Accept(this);
        foreach (var arm in match.Arms)
        {
            Within(_scope.Inner(), () =>
            {
                arm.Pattern.Accept(this);
                Tests(arm.Where);
                return Block(arm.Body);
            });
        }

        return null;
    }

    /// <summary>
    /// A name read as a value or called: what the scope binds it to, or, where a variant bears it, open, since only the
    /// type expected there settles which; a name neither binds is refused.
    /// </summary>
    public Symbol? VisitName(HirName name)
    {
        var text = name.Name.Text;
        var scoped = _scope.Value(text);
        if (scoped is not null)
        {
            Capture(text, scoped);
        }
        else
        {
            scoped = ValueParameter(text);
        }

        return _state.Write(name.Symbol, Named(name, scoped));
    }

    /// <summary>
    /// The value parameter the scope binds <paramref name="name"/> to, as `n` of `fn f&lt;n: Size&gt;` or of
    /// `String&lt;size: n&gt;`, which a body reads as the value each instance pins it to, known when compiling, so no
    /// lambda captures it; null for a type parameter, which is no value, and for a name the scope binds to none.
    /// </summary>
    private TypeParameterSymbol? ValueParameter(string name)
    {
        if (_scope.Type(name) is { Declaration: HirTypeParameter { Kind: not null } } parameter)
        {
            return parameter;
        }

        return null;
    }

    /// <summary>
    /// What <paramref name="name"/> reads, which the scope binds to <paramref name="scoped"/> or to nothing: open among
    /// the variants of its name this file reaches, else what the scope binds, as this file reaches it, so a header's
    /// constant reads no private constant; open when it reaches neither and is a word glued to an integer body, which
    /// the checker reads as a marked literal where a claim owns the word; the record of no field it names, whose one
    /// value it is, as `EndOfInput`; refused otherwise, as private when a variant of another module bears the name.
    /// </summary>
    private Symbol Named(HirName name, Symbol? scoped)
    {
        var text = name.Name.Text;
        var declared = Declarations.Variants(text);
        var variants = _state.Reachable(_reader, declared);
        if (variants.Count > 0)
        {
            return new OpenVariantSymbol(variants, scoped);
        }

        if (scoped is not null)
        {
            return _state.Reach(_reader, name.Span, name.Name, scoped);
        }

        if (declared.Count > 0)
        {
            return _state.Reach(_reader, name.Span, name.Name, declared[0]);
        }

        if (_state.Open(name) is { } literal)
        {
            return literal;
        }

        if (_types.Of(text, generic: false, _scope) is RecordSymbol { Record.Fields: null } record)
        {
            return _state.Reach(_reader, name.Span, name.Name, record);
        }

        return _state.Refusals.Unbound(name.Span, name.Name);
    }

    /// <summary>
    /// Notes <paramref name="local"/>, which <paramref name="name"/> refers to here, captured by each lambda read now
    /// that it is declared outside of, when the function read now declares it: a function of the module, bound outside
    /// every function, is no capture.
    /// </summary>
    private void Capture(string name, Symbol local)
    {
        var binder = _scope.Binder(name)!;
        if (_function is null || !binder.Within(_function))
        {
            return;
        }

        foreach (var lambda in _lambdas.Where(lambda => !binder.Within(lambda.Fence) && !lambda.Captured.Contains(local)))
        {
            lambda.Captured.Add(local);
        }
    }

    public Symbol? VisitApply(HirApply apply)
    {
        _state.Write(apply.Declaration, Declarations.Operator([apply.Operator], apply.Infix));
        apply.First.Accept(this);
        apply.Second?.Accept(this);
        return null;
    }

    /// <summary>
    /// A type test, whose pattern binds nothing outside it. A subject that names a type and no value, as `Int` in
    /// `Int is i64`, names that type: a type on the left of `is` is the checker's to refuse.
    /// </summary>
    public Symbol? VisitTypeTest(HirTypeTest test)
    {
        if (test.Subject is HirName name && TypeOnly(name) is { } type)
        {
            _state.Write(name.Symbol, _state.Reach(_reader, name.Span, name.Name, type));
        }
        else
        {
            test.Subject.Accept(this);
        }

        Within(_scope.Inner(), () => test.Pattern.Accept(this));
        return null;
    }

    /// <summary>The type <paramref name="name"/> names when no value and no variant bears its name; else null.</summary>
    private Symbol? TypeOnly(HirName name)
    {
        var text = name.Name.Text;
        if (_scope.Value(text) is not null || Declarations.Variants(text).Count > 0)
        {
            return null;
        }

        return _types.Of(text, generic: false, _scope);
    }

    public Symbol? VisitCoercion(HirCoercion coercion)
    {
        coercion.Value.Accept(this);
        _types.Value(coercion.Target, _scope, TypePlace.Setting);
        return null;
    }

    public Symbol? VisitPath(HirPath path)
    {
        _paths.Value(path, _scope);
        return null;
    }

    /// <summary>
    /// A call: through a name, a path, or a method on a value, which is open; `trait.add(a, b)` calls the operator's
    /// trait's method. A path a coercion converts, `Floor::iadd::&lt;i8&gt;(a, b)`, is still the path called: where its
    /// type arguments stand is the checker's to refuse.
    /// </summary>
    public Symbol? VisitCall(HirCall call)
    {
        if (call.Callee is HirPath path)
        {
            _paths.Callee(path, call.Span, _scope);
        }
        else if (call.Callee is HirCoercion { Value: HirPath converted } coercion)
        {
            _paths.Callee(converted, call.Span, _scope);
            _types.Value(coercion.Target, _scope, TypePlace.Setting);
        }
        else if (call.Callee is HirMockMember mocked)
        {
            MockFunction(mocked);
        }
        else if (call.Callee is HirField method)
        {
            var target = method.Target.Accept(this);
            var symbol = _state.Write(method.Symbol, target is WitnessSymbol witness ? Method(witness, method) : Methods(method));
            _types.Arguments(method.Name, method.Arguments, symbol, _scope, TypePlace.Setting);
        }
        else
        {
            call.Callee.Accept(this);
        }

        foreach (var argument in call.Arguments)
        {
            argument.Accept(this);
        }

        return null;
    }

    public Symbol? VisitField(HirField field)
    {
        field.Target.Accept(this);
        _state.Write(field.Symbol, OpenField(field.Span, field.Name));
        return null;
    }

    /// <summary>Every field of the name <paramref name="name"/>, open where the value's type settles it; refused when no record or variant declares one.</summary>
    private Symbol OpenField(HirSpan at, Token name)
    {
        var fields = Declarations.Fields(name.Text);
        return fields.Count > 0 ? new OpenFieldSymbol(fields) : _state.Refusals.Refuse(at, name,
            $"no record or variant declares a field `{name.Text}`", "Read a field the record declares.", ErrorCodes.NoField);
    }

    /// <summary>Every method of the name <paramref name="method"/> calls on a value, open; refused when no trait declares one.</summary>
    private Symbol Methods(HirField method)
    {
        var name = method.Name.Text;
        var methods = Declarations.Methods(name);
        if (methods.Count == 0)
        {
            return _state.Refusals.Refuse(method.Span, method.Name, $"no trait declares a method `{name}`",
                "Call a method an impl gives the value's type, or read a field without `()`.", ErrorCodes.NoMethod);
        }

        if (method.Arguments is not null && !_types.Agrees(methods))
        {
            var traits = string.Join(", ", methods.Select(each => $"`{each.Trait.Head.Name.Text}`"));
            var first = methods[0].Trait.Head.Name.Text;
            return _state.Refusals.Refuse(method.Span, method.Name,
                $"`{name}` names type arguments, and the methods `{name}` of {traits} declare other type parameters, so which one it names is not known before its receiver's type is",
                $"Name the trait, as in `{first}::{name}<…>(x)`.", ErrorCodes.MethodArgumentsDisagree);
        }

        return new OpenMethodSymbol(methods);
    }

    /// <summary>
    /// `StdioConsole::mock.lines`: the field of that name of the mock its module holds, of the stdlib or the project;
    /// refused when no module of that name holds a mock, or its mock has no such field.
    /// </summary>
    public Symbol? VisitMockMember(HirMockMember read)
    {
        if (Mock(read) is not { } mock)
        {
            return null;
        }

        var module = read.Module.Text;
        if (mock.State.Fields.FirstOrDefault(field => field.Name.Text == read.Member.Text) is not { } field)
        {
            _state.Write(read.Symbol, _state.Refusals.Refuse(read.Span, read.Member, $"the mock of `{module}` has no field `{read.Member.Text}`",
                "Read a field its `mock { … }` declares with `let`.", ErrorCodes.UnknownMockMember));
            return null;
        }

        _state.Write(read.Symbol, _state.Read(field.Declares));
        return null;
    }

    /// <summary>
    /// `StdioConsole::mock.feed`, the callee of a call: the function of that name of the mock its module holds, of the
    /// stdlib or the project; refused when no module of that name holds a mock, or its mock has no such function.
    /// </summary>
    private void MockFunction(HirMockMember called)
    {
        if (Mock(called) is not { } mock)
        {
            return;
        }

        var module = called.Module.Text;
        if (mock.Functions.FirstOrDefault(function => function.Name.Text == called.Member.Text) is not { } function)
        {
            _state.Write(called.Symbol, _state.Refusals.Refuse(called.Span, called.Member, $"the mock of `{module}` has no function `{called.Member.Text}`",
                "Call a function its `mock { … }` declares with `fn`.", ErrorCodes.UnknownMockMember));
            return;
        }

        _state.Write(called.Symbol, _state.Read(function.Declares));
    }

    /// <summary>
    /// The mock the module <paramref name="read"/> names holds, of the stdlib or the project; null, and the read
    /// refused, when no module of that name holds one.
    /// </summary>
    private HirMock? Mock(HirMockMember read)
    {
        var module = read.Module.Text;
        if (Declarations.Mock(module) is { } mock)
        {
            return mock;
        }

        _state.Write(read.Symbol, _state.Refusals.Refuse(read.Span, read.Module, $"no module `{module}` holds a mock",
            "Read the mock of a module that provides an effect and holds one, as in `StdioConsole::mock.lines`.", ErrorCodes.NoMock));
        return null;
    }

    public Symbol? VisitIndex(HirIndex index)
    {
        index.Target.Accept(this);
        index.Index.Accept(this);
        return null;
    }

    public Symbol? VisitCollect(HirCollect collect)
    {
        collect.Loop.Accept(this);
        return null;
    }

    /// <summary>
    /// A pipe: its first value, then each step. A step by its name is its call. A lambda step is fenced as a lambda is:
    /// it captures what its body reads from outside it, which it never writes.
    /// </summary>
    public Symbol? VisitPipe(HirPipe pipe)
    {
        pipe.Operand.Accept(this);
        foreach (var step in pipe.Steps)
        {
            if (step is HirLambdaStep lambda)
            {
                Fenced(lambda, lambda.Parameters, lambda.Body);
            }
            else
            {
                ((HirNamedStep)step).Call.Accept(this);
            }
        }

        return null;
    }

    /// <summary>The value coming down a pipe names nothing.</summary>
    public Symbol? VisitPiped(HirPiped piped) => null;

    /// <summary>
    /// An await binds what its send answers and the ticket that answer holds where it stands, and its answer reads the
    /// ticket.
    /// </summary>
    public Symbol? VisitAwait(HirAwait awaited)
    {
        awaited.Asked.Accept(this);
        awaited.Ticket.Accept(this);
        awaited.Answer.Accept(this);
        return null;
    }

    public bool VisitLiteral(HirLiteralPattern pattern)
    {
        pattern.Literal.Accept(this);
        return true;
    }

    /// <summary>
    /// `Some(v)`, `Circle { r }`, `Shape::Circle { r }` or `Some(Circle { r })`: the variant, and each pattern it
    /// holds, which binds its own names. A variant named bare is open, and so is a type with its arguments,
    /// `List&lt;i64, size: 3&gt;`, a member of the subject's guard, and a record, `NoPath { from }`, a side of the
    /// subject's union. Through its data type the variant is settled, and each field in braces must be one it declares;
    /// named bare, a field no variant or record of its name declares is refused, since the subject's type can settle
    /// none. A field named twice is refused, and its name alone declares its own binding, which no name reaches.
    /// </summary>
    public bool VisitVariant(HirVariantPattern pattern)
    {
        var variant = pattern.Path is [var bare] ? Bare(bare) : _paths.Pattern(pattern.Path, pattern.Span, _scope);
        var named = new HashSet<string>(StringComparer.Ordinal);
        foreach (var field in pattern.Values?.Fields ?? [])
        {
            if (field.Name is not { } name)
            {
                field.Pattern.Accept(this);
                continue;
            }

            var twice = !named.Add(name.Text);
            var refused = _state.Write(field.Refusal, FieldRefusal(pattern, variant, field, twice));
            if (field.Alone && refused is not null)
            {
                DeclareAlone(field, refused, twice);
            }
            else
            {
                field.Pattern.Accept(this);
            }
        }

        return true;
    }

    /// <summary>The refusal of the field <paramref name="field"/> when the pattern names it <paramref name="twice"/>, or when its <paramref name="variant"/> does not declare it; else null.</summary>
    private UnresolvedSymbol? FieldRefusal(HirVariantPattern pattern, Symbol variant, HirPatternField field, bool twice)
    {
        var name = field.Name!;
        if (twice)
        {
            return _state.Refusals.Field(field.Span, name);
        }

        return Undeclared(pattern, variant, field, name);
    }

    /// <summary>
    /// The field alone, `a`, binds by the field's name: a field refused binds the refusal, so no read of it is refused
    /// again, and a field named <paramref name="twice"/> binds a name no read reaches.
    /// </summary>
    private void DeclareAlone(HirPatternField field, UnresolvedSymbol refused, bool twice)
    {
        var binding = (HirBindingPattern)field.Pattern;
        if (twice)
        {
            Declare(binding, binding.Name, new BindingSymbol(binding, binding.Name), bind: false);
            return;
        }

        Declare(binding, binding.Name, refused, bind: true);
    }

    /// <summary>The refusal of the field <paramref name="name"/> that <paramref name="variant"/>, a pattern's, does not declare; else null.</summary>
    private UnresolvedSymbol? Undeclared(HirVariantPattern pattern, Symbol variant, HirPatternField field, Token name)
    {
        if (variant is VariantSymbol declared)
        {
            if (Field(declared.Fields, name.Text) is not null)
            {
                return null;
            }

            return _state.Refusals.Refuse(field.Span, name, $"`{declared.Data.Head.Name.Text}::{declared.Variant.Head.Name.Text}` has no field `{name.Text}`",
                "Bind the fields the variant declares.", ErrorCodes.NoField);
        }

        if (variant is not OpenCaseSymbol open)
        {
            return null;
        }

        List<FieldSymbol> candidates = [.. open.Candidates.OfType<VariantSymbol>().SelectMany(candidate => candidate.Fields),
            .. open.Candidates.OfType<RecordSymbol>().SelectMany(candidate => candidate.Fields)];
        if (Field(candidates, name.Text) is not null)
        {
            return null;
        }

        return _state.Refusals.Refuse(field.Span, name, $"no variant or record named `{pattern.Path[0].Name.Text}` has a field `{name.Text}`",
            "Bind the fields the variant or the record declares.", ErrorCodes.NoField);
    }

    /// <summary>
    /// Declares the binding <paramref name="name"/> of <paramref name="pattern"/> as <paramref name="symbol"/>, and binds
    /// it in the pattern's scope when <paramref name="bind"/>: a pattern binds each name once, so a second of a name,
    /// but `_`, is refused, and declares its own binding, which no name reaches.
    /// </summary>
    private void Declare(IHirLocalPattern pattern, Token name, Symbol symbol, bool bind = true)
    {
        _state.Write(pattern.Owner, Owner);
        _state.Write(pattern.Symbol, symbol);
        if (!bind)
        {
            return;
        }

        if (!name.Is(Syntax.Discard) && _scope.Binder(name.Text) == _scope)
        {
            _state.Refusals.Refuse(pattern.Span, name, $"this pattern binds `{name.Text}` twice", "Give each value it binds its own name.",
                ErrorCodes.DuplicateBinding);
            return;
        }

        _state.Bind(_scope, pattern.Span, name, symbol);
    }

    /// <summary>The case a pattern names by one name, a variant or, with type arguments, a type, which the subject's type settles.</summary>
    private Symbol Bare(HirPathSegment bare)
    {
        var symbol = _state.Write(bare.Symbol, Cases(bare.Span, bare.Name, [
            .. bare.Arguments is null ? Declarations.Variants(bare.Name.Text) : [],
            .. _types.Of(bare.Name.Text, generic: bare.Arguments is not null, _scope) is { } type ? [type] : Array.Empty<Symbol>()]));
        _types.Arguments(bare.Name, bare.Arguments, symbol, _scope, TypePlace.Naming);
        return symbol;
    }

    /// <summary>The field <paramref name="name"/> among <paramref name="fields"/>, a record's or a variant's, or null.</summary>
    private static FieldSymbol? Field(IReadOnlyList<FieldSymbol> fields, string name) => fields.FirstOrDefault(field => field.Name == name);

    /// <summary>
    /// `n: Int` binds the whole value of an open type; `sq: Square` the variant its type names, which the subject's
    /// type settles; `v` inside another pattern the value there.
    /// </summary>
    public bool VisitBinding(HirBindingPattern pattern)
    {
        if (pattern.Type is HirNamedType { Arguments: null, Through: [] } named && _state.Reachable(_reader, Declarations.Variants(named.Name.Text)) is { Count: > 0 } variants)
        {
            _state.Write(named.Symbol, new OpenCaseSymbol([.. variants, .. _types.Of(named, _scope) is { } type ? [type] : Array.Empty<Symbol>()]));
        }
        else if (pattern.Type is { } type)
        {
            _types.Value(type, _scope, TypePlace.Naming);
        }

        Declare(pattern, pattern.Name, new BindingSymbol(pattern, pattern.Name));
        return true;
    }

    /// <summary>`_`, which binds the value no code reads, and each case joined after it.</summary>
    public bool VisitDiscard(HirDiscardPattern pattern)
    {
        Declare(pattern, pattern.Name, new BindingSymbol(pattern, pattern.Name));
        return Joined(pattern);
    }

    /// <summary>A case named bare, a variant, a member or traits, which the subject's type settles, and each case joined after it.</summary>
    public bool VisitCase(HirCasePattern pattern)
    {
        _state.Write(pattern.Symbol, Case(pattern.Span, pattern.Name));
        return Joined(pattern);
    }

    private bool Joined(HirBarePattern pattern)
    {
        foreach (var joined in pattern.Joined)
        {
            _state.Write(joined.Symbol, Case(joined.Span, joined.Name));
        }

        return true;
    }

    /// <summary>Every variant, type and trait a bare case's name may be.</summary>
    private Symbol Case(HirSpan at, Token name) => Cases(at, name, [
        .. Declarations.Variants(name.Text),
        .. _types.Of(name.Text, generic: false, _scope) is { } type ? [type] : Array.Empty<Symbol>(),
        .. Declarations.Trait(name.Text) is { } trait ? [trait] : Array.Empty<Symbol>()]);

    /// <summary>
    /// The case <paramref name="name"/> names, open among the <paramref name="candidates"/> this file reaches; refused when
    /// nothing declared bears its name, or as private when only another module's own items do.
    /// </summary>
    private Symbol Cases(HirSpan at, Token name, IReadOnlyList<Symbol> candidates)
    {
        var reached = _state.Reachable(_reader, candidates);
        if (reached.Count > 0)
        {
            return new OpenCaseSymbol(reached);
        }

        if (candidates.Count > 0)
        {
            return _state.Reach(_reader, at, name, candidates[0]);
        }

        return _state.Refusals.Refuse(at, name, $"no variant, type or trait is named `{name.Text}`{Meant(name)}",
            "Name a variant of the subject's data type, or a type or a trait its guard names.", ErrorCodes.UnknownType);
    }

    /// <summary>The hint at the variant, type or trait this file reaches that <paramref name="name"/> most likely meant, or nothing when none is close.</summary>
    private string Meant(Token name)
    {
        var reached = new List<string>();
        foreach (var (text, declared) in Declarations.Cases())
        {
            if (_state.Reaches(_reader, declared))
            {
                reached.Add(text);
            }
        }

        var meant = Spelling.Closest(name.Text, reached);
        if (meant is null)
        {
            return "";
        }

        return $"; did you mean `{meant}`?";
    }

    /// <summary>The method of the operator's trait that <paramref name="method"/> names.</summary>
    private Symbol Method(WitnessSymbol witness, HirField method)
    {
        if (witness.Attribute.Type is not HirNamedType written || Declarations.Trait(written.Name.Text) is not { } trait)
        {
            return Methods(method);
        }

        var found = trait.Methods.FirstOrDefault(declared => declared.Method.Name.Text == method.Name.Text);
        if (found is not null)
        {
            return found;
        }

        return _state.Refusals.Method(method.Span, method.Name, trait);
    }

    /// <summary>The guards of an arm's `where`, each of a type parameter in scope.</summary>
    private void Tests(HirWhere? where)
    {
        _state.Refusals.NoBounds(where);
        foreach (var guard in where?.Guards ?? [])
        {
            _state.Write(guard.Symbol, (Symbol?)_scope.Type(guard.Name.Text) ?? _state.Refusals.Refuse(guard.Span, guard.Name,
                $"`{guard.Name.Text}` is no type parameter here, so an arm cannot test it",
                "Test a type parameter of the function or of its impl, as in `| Some(t) where T is Area =>`.", ErrorCodes.UnknownType));
            _types.Guard(guard.First, _scope);
            foreach (var joined in guard.Joined)
            {
                _types.Guard(joined.Type, _scope);
            }
        }
    }

    /// <summary>A block in a scope of its own.</summary>
    private bool Block(HirBlock block) => Within(_scope.Inner(), () => Statements(block));

    private bool Statements(HirBlock block)
    {
        foreach (var statement in block.Statements)
        {
            statement.Accept(this);
        }

        block.Tail?.Accept(this);
        return true;
    }

    /// <summary>Runs <paramref name="resolve"/> in <paramref name="scope"/>, then returns to the scope read before.</summary>
    private bool Within<T>(Scope scope, Func<T> resolve)
    {
        var outer = _scope;
        _scope = scope;
        resolve();
        _scope = outer;
        return true;
    }

    /// <summary>The field a literal writes of what it builds: a field of a record or a variant, open for a variant named bare, refused with what it builds.</summary>
    private sealed class FieldOf(ResolverState state, HirFieldValue field) : SymbolDefault<Symbol>
    {
        public override Symbol VisitRecord(RecordSymbol symbol) => Of(symbol.Fields, symbol.Record);

        public override Symbol VisitVariant(VariantSymbol symbol) => Of(symbol.Fields, symbol.Variant);

        /// <summary>
        /// A field of each variant the literal may build, or of the record of its name the scope sees; refused when none
        /// of them declares it.
        /// </summary>
        public override Symbol VisitOpenVariant(OpenVariantSymbol symbol)
        {
            List<FieldSymbol> fields = [.. symbol.Candidates.SelectMany(variant => variant.Fields).Concat(symbol.Scoped is RecordSymbol record ? record.Fields : [])
                .Where(candidate => candidate.Name == field.Name.Text)];
            return fields.Count > 0 ? new OpenFieldSymbol(fields) : state.Refusals.Refuse(field.Span, field.Name,
                $"no variant named `{symbol.Candidates[0].Variant.Name.Text}` has a field `{field.Name.Text}`", "Name only the fields the record declares.", ErrorCodes.NoField);
        }

        public override Symbol VisitUnresolved(UnresolvedSymbol symbol) => symbol;

        protected override Symbol Otherwise(Symbol symbol) =>
            throw new InvalidOperationException("a record literal builds no record or variant");

        /// <summary>
        /// The field of <paramref name="record"/> the literal writes: one of its fields, or `value` of a variant
        /// written `Some&lt;T&gt;`, which its type parameter declares.
        /// </summary>
        private Symbol Of(IReadOnlyList<FieldSymbol> fields, IHirRecord record) => (Symbol?)Field(fields, field.Name.Text) ?? state.Refusals.Refuse(field.Span, field.Name,
            $"`{record.Name.Text}` has no field `{field.Name.Text}`", "Name only the fields the record declares.", ErrorCodes.NoField);
    }
}
