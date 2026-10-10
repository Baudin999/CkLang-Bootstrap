using System.Collections.Immutable;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the declarations, statements and expressions of a parsed project in one recursive pass, and notes what it
/// settles in the program it hands on. A statement holds expressions, and an `if`, a `match` or a comprehension holds
/// blocks of statements, so the pass owns all three. An expression is typed one of two ways: by itself, through its visitor
/// method, or against the type its place expects, through <see cref="Expect"/> and <see cref="Coerce"/>. Its helpers
/// answer what they are handed and never call back. It stops at the first error.
/// </summary>
public sealed class TypeChecker : IItemVisitor, IStatementVisitor, IExpressionVisitor<CkType>
{
    /// <summary>The type an integer literal takes, which Types.ck declares.</summary>
    private const string IntName = "Int";

    /// <summary>The stdlib trait of `++`, which an append alone reads.</summary>
    private const string ConcatTrait = "Concat";

    private const string Argument = "argument";
    private const string LambdaParameter = "parameter";
    private const string LambdaOwner = "this lambda";

    private const string BranchWithoutValue = "this branch ends without a value, and the `if` answers one";
    private const string ArmWithoutValue = "this arm ends without a value, and the `match` answers one";
    private const string BodyWithoutValue = "this body ends without a value, and a comprehension writes one element per iteration";
    private const string LambdaWithoutValue = "this lambda's body ends without a value, and its type answers one";

    private const string LambdaTypeHelp = "Leave the type out, and the lambda takes it from its parameter, or write that type.";
    private const string MatchSource = "the match";
    private const string ArmTypeHelp = "Leave the type out, and the arm takes it from the subject, or write that type.";

    private const string OpenBoundedConversion =
        "Converting a bounded value into another bound is not settled for inline storage; it is an open question.";

    private readonly CheckedProgram _program;
    private readonly List<CheckedLocal> _locals;
    private readonly Scopes _scopes;
    private readonly TypeResolver _resolver;
    private readonly OperatorTable _operators;
    private readonly OperatorResolver _operatorResolver;
    private readonly RecordLiterals _records;
    private readonly ForLoops _loops;
    private readonly Writes _writes;
    private readonly Paths _paths;
    private readonly TraitCalls _traits;
    private readonly Effects _effects;

    private readonly IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> _modules;

    /// <summary>Every name the checker binds, for the agreement leg alone.</summary>
    private readonly BoundNames _bound;

    /// <summary>
    /// The resolver of a type written in the function being read, made once per function: a generic function's body
    /// names its type parameters, and is checked once, with each standing for every type a call may pin it to.
    /// </summary>
    private TypeResolver _written;

    /// <summary>The resolver of a type written where the checker reads now: <see cref="_written"/>, narrowed in a type arm.</summary>
    private TypeResolver Written => _scopes.NarrowedTypes is { } narrowing ? _written.Narrowed(narrowing) : _written;

    private TypeChecker(CheckedProgram program, List<CheckedLocal> locals, TypeResolver resolver,
        OperatorTable operators, IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> modules, Effects effects)
    {
        _bound = resolver.Bound;
        _program = program;
        _locals = locals;
        _resolver = resolver;
        _written = resolver;
        _operators = operators;
        _effects = effects;
        _modules = modules;
        _scopes = new Scopes(program.Owners, _bound);
        _operatorResolver = new OperatorResolver(program.Roster, operators, resolver);
        var state = new CheckerState(program, _scopes, _bound);
        _records = new RecordLiterals(state, resolver);
        _loops = new ForLoops(state);
        _writes = new Writes(state);
        _paths = new Paths(modules, effects, _bound);
        _traits = new TraitCalls(program.Roster, Given);
    }

    /// <summary>
    /// Checks a program against the stdlib units: their leaves, aliases and data types are its types, and their impls with the
    /// program's answer its operators, which <paramref name="operators"/> maps by glyph, and its trait calls. One resolver reads the types of both, so a record may not take
    /// a stdlib type's name. `Int` and `Bool`, the types every program needs, must be among them; a missing one is
    /// reported at <paramref name="types"/>, the unit that declares the stdlib's types. Every effect resolves to its
    /// provider by <paramref name="configuration"/>.
    /// </summary>
    public static CheckedProgram Check(IReadOnlyList<SourceFile> files, IReadOnlyList<SourceFile> stdlib, SourceFile types,
        OperatorTable operators, Configuration configuration) => Check(files, stdlib, types, operators, configuration, new BoundNames());

    /// <summary>
    /// <see cref="Check(IReadOnlyList{SourceFile}, IReadOnlyList{SourceFile}, SourceFile, OperatorTable, Configuration)"/>,
    /// noting each name it binds in <paramref name="bound"/>, as far as it reads: the agreement leg holds the resolver to it.
    /// </summary>
    public static CheckedProgram Check(IReadOnlyList<SourceFile> files, IReadOnlyList<SourceFile> stdlib, SourceFile types,
        OperatorTable operators, Configuration configuration, BoundNames bound)
    {
        new ProgramItems().Require(files);
        var effects = new Effects(files, configuration, bound);
        List<DataDecl> data = [.. stdlib.Concat(files).SelectMany(file => file.Kinds.Data)];
        var declared = new RecordDeclarations([.. files.SelectMany(file => file.Kinds.Records)], data);
        var stdlibTypes = StdlibTypes.Of(stdlib);
        RecordDeclarations.RequireParameters(data);
        bound.Variants(data);
        var resolver = new TypeResolver(declared.Names(stdlibTypes), declared.DeclaredNames(), declared.Generic(), stdlibTypes, bound);
        var roster = TraitRoster.Of(stdlib, files, stdlibTypes, operators, resolver);
        var records = declared.Resolve(resolver);
        var integer = resolver.Required(IntName, types) as IntegerType
            ?? throw new DiagnosticException(types.File, types.Module.Name.Span, $"the stdlib's `{IntName}` is not an integer type",
                $"Declare `{IntName}` as an alias of an integer leaf.", code: ErrorCodes.UnknownType);
        var truth = resolver.Required(BoolType.BoolName, types);
        var locals = new List<CheckedLocal>();
        var reached = new NodeTable<OperatorExpression, ResolvedOperator>();
        var names = new NodeTable<NameExpression, Node>();
        var program = new CheckedProgram(records, locals, new(), new(), new(), reached, names, new(), new(), new(), new(), roster,
            new CallGraph(names), new KnownValues(reached, new(), names), new(), new(), new(), new(), new(), integer, truth);
        var units = stdlib.Concat(files).ToList();
        FunctionDeclarations.RequireOnce(units.SelectMany(file => file.Kinds.Fns)
            .Concat(units.SelectMany(file => file.Kinds.Effects).SelectMany(effect => effect.Operations))
            .Concat(units.SelectMany(file => file.Kinds.Traits).SelectMany(trait => trait.Methods))
            .Concat(units.SelectMany(file => file.Kinds.Impls).SelectMany(impl => impl.Methods)));
        foreach (var declaration in stdlib.SelectMany(file => file.Kinds.Operators))
        {
            FunctionDeclarations.RequireOnce($"`{declaration.Glyph}`", declaration.Parameters.Parameters);
        }
        FunctionDeclarations.Signatures(files.SelectMany(file => file.Kinds.Fns)
            .Concat(files.SelectMany(file => file.Kinds.Effects).SelectMany(effect => effect.Operations))
            .Concat(files.SelectMany(file => file.Kinds.Impls).SelectMany(impl => impl.Methods)), program, resolver, roster);
        var modules = FunctionDeclarations.Modules(files);
        effects.RequireProviders(modules, resolver);
        var checker = new TypeChecker(program, locals, resolver, operators, modules, effects);
        foreach (var file in files)
        {
            checker.CheckFile(file);
        }

        program.Calls.Reach(checker._traits, program);
        return program;
    }

    /// <summary>The functions of a file's module are its outermost scope, so a call may name one declared later.</summary>
    private void CheckFile(SourceFile file)
    {
        _scopes.Push();
        foreach (var fn in _modules[file.Module.Name.Text])
        {
            _bound.Declare(fn.Name);
            _scopes.Bind(fn.Name, fn);
        }

        foreach (var item in file.Items)
        {
            item.Accept(this);
        }

        _scopes.Pop();
    }

    public void VisitConst(ConstDecl constant) => Expect(constant.Value, _resolver.Resolve(constant.Type));

    public void VisitFn(FnDecl fn) => CheckFn(fn);

    public void VisitImpl(ImplDecl impl)
    {
        foreach (var method in impl.Methods)
        {
            CheckFn(method);
        }
    }

    public void VisitLeaf(LeafDecl leaf) => Unreachable(leaf);

    public void VisitAlias(AliasDecl alias) => Unreachable(alias);

    public void VisitNewtype(NewtypeDecl newtype) => Unreachable(newtype);

    public void VisitOperator(OperatorDecl declaration) => Unreachable(declaration);

    /// <summary>
    /// A record, a data type, an effect and a trait hold no expression to check: an earlier pass declared each, and the
    /// visit requires that it resolved this very item.
    /// </summary>
    public void VisitRecord(RecordDecl record) =>
        Resolved(_program.Records.Named(record.Name.Text)?.Declaration == record, record.Name, nameof(RecordDeclarations));

    public void VisitData(DataDecl data) =>
        Resolved(_records.DataNamed(data.Name.Text) == data, data.Name, nameof(RecordDeclarations));

    public void VisitEffect(EffectDecl effect) => Resolved(_effects.Holds(effect), effect.Name, nameof(Effects));

    public void VisitTrait(TraitDecl trait) => Resolved(_program.Roster.Holds(trait), trait.Name, nameof(TraitRoster));

    /// <summary>A kind <see cref="ProgramItems"/> refuses in a program, so reaching the checker is a compiler bug.</summary>
    private static void Unreachable(Item item) => throw new InvalidOperationException(
        $"the checker reached `{item.Tokens().First().Text}`, which {nameof(ProgramItems)} refuses in a program");

    /// <summary>Throws when <paramref name="pass"/> did not resolve the item <paramref name="name"/> names, a compiler bug.</summary>
    private static void Resolved(bool resolved, Token name, string pass)
    {
        if (!resolved)
        {
            throw new InvalidOperationException($"the checker reached `{name.Text}`, which {pass} did not resolve");
        }
    }

    private void CheckFn(FnDecl fn)
    {
        var returns = _program.Results.Of(fn);
        var body = fn.Body!;
        var tail = body.Tail ?? throw new DiagnosticException(body.File, body.Span,
            $"`{fn.Name.Text}` returns {returns}, but its body ends without a value",
            "End the body with an expression of the return type, without a `;`.");
        _scopes.Enter(fn);
        _written = _resolver.Within(fn, _program.Roster.Traits);
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            _bound.Declare(parameter.Name);
            _scopes.Bind(parameter.Name, parameter);
        }

        CheckStatements(body.Statements);
        Expect(tail, returns);
        _written = _resolver;
        _scopes.Pop();
        EffectRows.Require(fn, _program.Calls.From(fn), _program.Calls.Passed(fn), _effects);
    }

    private void CheckStatements(IEnumerable<Statement> statements)
    {
        foreach (var statement in statements)
        {
            statement.Accept(this);
        }
    }

    public void VisitLet(LetStatement let)
    {
        var type = Written.ResolveStored(let.Type);
        Expect(let.Value, type);
        _program.Stored.Note(let, type);
        _bound.Declare(let.Name);
        _scopes.Bind(let.Name, let);
        var caller = _scopes.Caller!;
        if (_resolver.TypeParameters(caller).Count == 0)
        {
            _locals.Add(new CheckedLocal(caller, let));
        }
    }

    public void VisitWithMut(WithMutStatement write)
    {
        var root = Places.Root(write.Target);
        _writes.RequireOwn(root);
        _writes.RequireMutable(root, root.Accept(this));
        var target = write.Target.Accept(this);
        _writes.RequireUnheld(write.Target, root);
        if (!Append(write, target))
        {
            Expect(write.Value, target);
        }
    }

    public void VisitWhile(WhileStatement loop)
    {
        if (!IntegerLiterals.TryRead(loop.Bound, out var bound) || bound <= 0 || !_program.Int.Holds(bound))
        {
            throw new DiagnosticException(loop.File, loop.Bound.Span,
                $"the iteration bound `{loop.Bound.Text}` is not a positive Int",
                "Write the most iterations this loop may take, a number from 1 up.");
        }

        _program.Bounds.Note(loop, bound);
        RequireTruth(loop.Condition);
        Valueless(loop.Body);
    }

    public void VisitIf(IfStatement statement) => Valueless(statement.If);

    public void VisitMatch(MatchStatement statement) => Valueless(statement.Match);

    public void VisitFor(ForStatement loop)
    {
        Enter(loop.Clause);
        Valueless(loop.Body);
        _scopes.Pop();
    }

    /// <summary>
    /// A name reads the local it refers to; a function is a value only when it is called or passed to a parameter of
    /// type `Fn`, and `_` binds a value no code reads.
    /// </summary>
    public CkType VisitName(NameExpression name)
    {
        var named = _scopes.Find(name);
        if (named.Function is not null)
        {
            throw new DiagnosticException(name.File, name.Span,
                $"`{name.Name.Text}` is a function, which is a value only when it is called or passed to a parameter of type `Fn(…) -> …`",
                $"Call it, as in `{name.Name.Text}(…)`.");
        }

        if (named.Parameter is { Discarded: true })
        {
            throw new DiagnosticException(name.File, name.Span, "`_` binds a value no code reads",
                "Bind the value to a name, as in `| n =>`, to read it.");
        }

        var declaration = named.Declaration!;
        _program.Names.Note(name, declaration);
        _bound.Scoped(name.Name, declaration);
        return _program.Types.Note(name, Narrowed(_program.Stored.Of(declaration)));
    }

    /// <summary>An integer literal that no place gives a type is an Int.</summary>
    public CkType VisitInteger(IntegerExpression literal) => Number(literal, _program.Int);

    /// <summary>
    /// An integer literal of <paramref name="type"/>, which must hold its value; the compiler knows that value from
    /// here on. One that does not fit is refused at the literal.
    /// </summary>
    private CkType Number(IntegerExpression literal, IntegerType type)
    {
        if (!IntegerLiterals.TryRead(literal.Literal, out var digits))
        {
            throw new DiagnosticException(literal.File, literal.Span,
                $"`{literal.File.Slice(literal.Span)}` does not fit `{type}`, which holds {type.Min} to {type.Max}",
                "Write a value the target type holds.", code: ErrorCodes.KnownValueDoesNotFit);
        }

        _program.Known.Literals.Note(literal, KnownValues.Fit(literal.Sign is null ? digits : -digits, type, literal));
        return _program.Types.Note(literal, type);
    }

    public CkType VisitString(StringExpression literal) =>
        throw new DiagnosticException(literal.File, literal.Span, "a string literal takes its bound from where it is written",
            "Write it where a String<N> is expected, as in `let s: String<8> = \"hi\";`.");

    public CkType VisitList(ListExpression list) =>
        throw new DiagnosticException(list.File, list.Span, "a list literal needs a declared list type",
            "Bind it with a type, as in `let xs: List<Int, 4> = [1, 2];`.");

    public CkType VisitComprehension(ComprehensionExpression comprehension) =>
        throw new DiagnosticException(comprehension.File, comprehension.Span, "a comprehension needs a declared list type",
            "Bind it with a type, as in `let doubled: List<Int, 4> = [for n in xs => n * 2];`.");

    /// <summary>
    /// A lambda typed by itself, which no parameter of type `Fn` takes: stored, or written where a value is expected.
    /// One with a parameter that leaves out its type has nothing to give it one.
    /// </summary>
    public CkType VisitLambda(LambdaExpression lambda) =>
        throw (lambda.Parameters.FirstOrDefault(parameter => parameter.Type is null) is { } untyped
            ? new DiagnosticException(untyped.File, untyped.Name.Span,
                $"nothing gives the type of the lambda's parameter `{untyped.Name.Text}` here",
                "A lambda takes its parameter types from the parameter of type `Fn(…) -> …` it is passed to; pass it to one.",
                code: ErrorCodes.CannotInfer)
            : new DiagnosticException(lambda.File, lambda.Span,
                "a lambda is passed straight into a call, to a parameter of type `Fn(…) -> …`, and is no value to store",
                "Pass it to such a parameter, as in `count(n => n > 2, xs)`."));

    /// <summary>`true`, `false` and the true of a comprehension without a filter are each a Bool.</summary>
    public CkType VisitBool(BoolExpression literal) => _program.Types.Note(literal, _program.Bool);

    /// <summary>
    /// An operator whose body is written out is checked as the `if` its body is; any other has its operands typed first,
    /// then resolves through its trait to a Floor leaf. A sum the compiler knows must fit the type it answers. A type
    /// test is an operand only of a written operator, as `s is P &amp;&amp; s.r &gt; 2`: `not` after `is` negates it.
    /// </summary>
    public CkType VisitOperator(OperatorExpression application)
    {
        if (application.Written is null && application.Operands.Select(ExpectedLiterals.Unwrap).OfType<IsExpression>().FirstOrDefault() is { } test)
        {
            throw application.Infix
                ? new DiagnosticException(test.File, test.Span,
                    $"`{test.File.Slice(test.Span)}` is a type test, and joining it with `{application.Operator.Text}` is a later vertical",
                    "Test alone, as in `if s is P { … }`, or join the test with `&&` or `||`, as in `s is P && n > 0`.")
                : new DiagnosticException(test.File, test.Span,
                    $"`{test.File.Slice(test.Span)}` is a type test, which `{application.Operator.Text}` does not negate",
                    "Negate a type test with the type operator `not`, as in `s is not P`.");
        }

        return _operatorResolver.Written(application, _program.Bool) is { } written
            ? WrittenOut(application, written)
            : Applied(application, Operands(application));
    }

    /// <summary>
    /// `a &amp;&amp; b` or `a || b` as the `if` Operators.ck writes for it: every operand is exactly a Bool, and the
    /// operand a branch reads is checked in that branch, so a branch a known condition rules out makes no call site,
    /// and so `s.r` in `s is Circle &amp;&amp; s.r &gt; 2` reads the field `r` of a Circle.
    /// </summary>
    private CkType WrittenOut(OperatorExpression application, Choice choice)
    {
        Expect(choice.Condition, _program.Bool);
        return _program.Types.Note(application, Conditional(choice, tail =>
        {
            Expect(tail, _program.Bool);
            return _program.Bool;
        }));
    }

    /// <summary>
    /// <paramref name="application"/> over operands of <paramref name="operands"/>, resolved through its trait. A sum the
    /// compiler knows must fit the type it answers.
    /// </summary>
    private CkType Applied(OperatorExpression application, List<CkType> operands)
    {
        var resolved = _program.Operators.Note(application, _operatorResolver.Resolve(application, operands));
        if (resolved.Result is IntegerType integer)
        {
            RequireHeld(application, integer);
        }

        return _program.Types.Note(application, resolved.Result);
    }

    /// <summary>
    /// The type of each operand. Every operand but an integer literal, or an operator over literals alone, is typed by
    /// itself first, in source order; such an operand then takes the integer type of the other operand, on either side,
    /// or else <paramref name="placed"/>, the type of the place an operator over literals alone is written in, and
    /// without either it stays Int.
    /// </summary>
    private List<CkType> Operands(OperatorExpression application, IntegerType? placed = null)
    {
        var typed = application.Operands
            .Select(operand => ExpectedLiterals.LiteralsAlone(operand) ? null : operand.Accept(this)).ToList();
        var other = typed.OfType<IntegerType>().FirstOrDefault() ?? placed;
        return [.. application.Operands.Zip(typed, (operand, type) =>
            type ?? (other is null ? null : Fitted(operand, other)) ?? operand.Accept(this))];
    }

    public CkType VisitParen(ParenExpression paren) => _program.Types.Note(paren, paren.Inner.Accept(this));

    /// <summary>
    /// `s is P` answers a Bool: whether a data value is the variant P, or a guarded `T` the member P or the traits P names. The subject's type
    /// decides which, and the case must be one it has. The left is a value; a type there is a later vertical.
    /// </summary>
    public CkType VisitIs(IsExpression test)
    {
        if (_scopes.Bound(test.Subject) is { Name: { } name, Declaration: null } && Written.Declares(name.Name.Text))
        {
            throw new DiagnosticException(name.File, name.Span,
                $"`{name.Name.Text}` is a type, and a type on the left of `is`, as in `Int is i64`, is a later vertical",
                "Test a value, as in `t is i32`; the left of `is` is a value.");
        }

        var subject = test.Subject.Accept(this);
        var data = _program.Records.DataOf(subject);
        if (data is null && TypeParameter.Testing(subject) is null)
        {
            throw new DiagnosticException(test.Subject.File, test.Subject.Span,
                $"`{test.File.Slice(test.Subject.Span)}` is {subject}, and `is` tests the variant of a data value or the member of a guarded type parameter",
                "Test a data value, as in `s is P`, or a value of a type parameter guarded by a union, as in `t is i32`.",
                code: ErrorCodes.Mismatch);
        }

        new MatchPatterns(null, subject, data, _program.Variants, _program.Narrower, Written, RuledOut(Narrows(test.Subject, subject)), _program.Roster.Traits)
            .Test(test.Pattern);
        return _program.Types.Note(test, _program.Bool);
    }

    public CkType VisitCoercion(CoercionExpression coercion)
    {
        var target = Written.Resolve(coercion.Target);
        Coerce(coercion.Value, target);
        return _program.Types.Note(coercion, target);
    }

    /// <summary>
    /// A path whose last name is a type was meant as a coercion, as in `x::u8`. Any other names a variant, as in
    /// `Color::Red`.
    /// </summary>
    public CkType VisitPath(PathExpression path)
    {
        var text = path.File.Slice(path.Span);
        if (path.Segments is [.., var owner, { Arguments: null } last] && _resolver.Declares(last.Name.Text))
        {
            throw new DiagnosticException(path.File, path.Span,
                $"`{text}` is a path, and `{last.Name.Text}` is a type; a coercion is `{path.File.Slice(TextSpan.Cover(path.Span, owner.Span))}::<{last.Name.Text}>`",
                "`a::b` is always a path, and `::<T>` always a coercion.");
        }

        return Built(path, _records.Check(path));
    }

    /// <summary>
    /// `Floor::iadd::&lt;i8&gt;(a, b)` converts a path; the type arguments belong on its last name. A call through a data
    /// type's path builds a variant, as `Option&lt;Int&gt;::Some(5)` does, and `xs.len()` reads the live length every list
    /// has, an Int.
    /// </summary>
    public CkType VisitCall(CallExpression call)
    {
        if (call.Callee is CoercionExpression { Value: PathExpression path } coercion)
        {
            var named = $"{call.File.Slice(path.Span)}<{call.File.Slice(coercion.Target.Span)}>";
            throw new DiagnosticException(call.File, coercion.Span,
                $"`{call.File.Slice(coercion.Span)}` converts a path; type arguments sit on the name, as in `{named}(…)`",
                "`::<T>` is always a coercion, and a path's type arguments follow the name they belong to.");
        }

        if (_records.Builds(call) is { } variant)
        {
            return Built(call, _records.Check(call, variant, Inferred(call)));
        }

        if (_scopes.Bound(call.Callee) is { Name: { } name, Parameter: { } parameter }
            && _program.Stored.Of(parameter) is FnType fn)
        {
            return Apply(call, name, parameter, fn);
        }

        var method = call.Callee as FieldExpression;
        var receives = method?.Target.Accept(this);
        if (Callee(call, receives) is not { } callee)
        {
            RequireArity(call, method!.Name.Text, 1, 1 + call.Arguments.Count);
            _program.Lengths.Note(call, method.Target);
            return _program.Types.Note(call, _program.Int);
        }

        if (callee.Given is { } trait)
        {
            return Dispatched(call, callee, trait);
        }

        var types = FitArguments(call, callee);
        _program.Calls.Add(call, callee with { Types = types }, _scopes);
        return _program.Types.Note(call, Substitution.Of(_program.Results.Of(callee.Function), callee.Function, types));
    }

    /// <summary>
    /// `t.area()`, a method the guard of the receiver's type parameter gives: checked once, against the trait's method
    /// with the trait's type parameter naming the receiver's type. Each specialisation reaches its impl's method later.
    /// </summary>
    private CkType Dispatched(CallExpression call, ResolvedCall given, TraitDecl trait)
    {
        var method = given.Function;
        var parameters = method.Signature.Parameters.Parameters;
        RequireArity(call, method.Name.Text, parameters.Count, given.Arguments.Count);
        var applied = _resolver.Applying(trait, _program.Types.Of(given.Arguments[0]));
        foreach (var (argument, index) in given.Arguments.Select((argument, index) => (argument, index)).Skip(given.Typed))
        {
            Expect(argument, applied.ResolveParameter(parameters[index].Type!), given.Pins(index));
        }

        _program.Calls.Defer(call, new Deferral(_scopes.Caller!, Given: given), _scopes);
        return _program.Types.Note(call, applied.ResolveStored(method.Signature.Returns));
    }

    /// <summary>An `if` whose value is used, each branch's value typed by itself.</summary>
    public CkType VisitIf(IfExpression conditional) =>
        _program.Types.Note(conditional, Conditional(conditional, value => value.Accept(this)));

    /// <summary>A `match` whose value is used, each arm's value typed by itself.</summary>
    public CkType VisitMatch(MatchExpression match) => _program.Types.Note(match, Matched(match, value => value.Accept(this)));

    public CkType VisitRecord(RecordExpression record) => Built(record, _records.Check(record, Inferred(record)));

    /// <summary>The type arguments a variant's path leaves out, each the type of the value that gives it, typed by itself.</summary>
    private List<CkType> Inferred(Expression literal) => [.. _records.Inferring(literal).Select(value => value.Accept(this))];

    /// <summary>
    /// A field of a record, or of the one variant a data value can still be where it is read, as `s.r` in
    /// `if s is Circle { s.r }`.
    /// </summary>
    public CkType VisitField(FieldExpression field)
    {
        var type = field.Target.Accept(this);
        var record = _program.Records.RecordOf(type) ?? Through(field, type);
        var found = record?.Field(field.Name.Text);
        if (found is not null)
        {
            _bound.Note(field.Name, record!.FieldName(found.Name));
        }

        return found is not null ? _program.Types.Note(field, found.Type)
            : throw TypeParameter.Lacks(field.Target, type, $"no field `{field.Name.Text}`") ?? new DiagnosticException(field.File,
                field.Name.Span, $"{record?.Type ?? type} has no field `{field.Name.Text}`", "Read a field the record declares.");
    }

    /// <summary>
    /// The variant a field read of a data value goes through, noted for lowering: the one variant the tests around leave
    /// its name, which must be a parameter or a `let` without `mut`. Null when <paramref name="type"/> is no data type.
    /// </summary>
    private CheckedRecord? Through(FieldExpression field, CkType type)
    {
        if (_program.Records.DataOf(type) is not { } data)
        {
            return null;
        }

        var target = field.File.Slice(field.Target.Span);
        var name = field.Name.Text;
        if (Narrows(field.Target, type) is not { } narrowing)
        {
            throw new DiagnosticException(field.File, field.Target.Span,
                _scopes.Bound(ExpectedLiterals.Unwrap(field.Target)).Mutable
                    ? $"`{target}` is a `let mut`, which can change, so no test narrows it to one variant of {type} to read `{name}` from"
                    : $"`{target}` is no name a test narrows, so it may be any variant of {type} to read `{name}` from",
                "Read the field from a parameter or a `let` without `mut` that a test narrows, or bind it in a `match` arm.",
                code: ErrorCodes.NotNarrowable);
        }

        var ruledOut = RuledOut(narrowing);
        var left = narrowing.Cases.Where(variant => !ruledOut.Contains(variant)).Cast<string>().ToList();
        if (left is [])
        {
            throw new DiagnosticException(field.File, field.Span,
                $"no variant of {type} is left here, since the tests around rule out every one, so `{target}.{name}` is never read",
                "Remove the read, or the test that rules out the variant it reads.", code: ErrorCodes.NoVariantLeft);
        }

        if (left is not [var only])
        {
            var holder = left.FirstOrDefault(variant => data.Variant(variant)!.Field(name) is not null) ?? left[0];
            throw new DiagnosticException(field.File, field.Span,
                $"`{target}` may be any of {string.Join(", ", left)} here, so `{name}` is read through no one variant",
                $"Read `{name}` after a test leaves one variant, as in `if {target} is {holder} {{ {target}.{name} }}`.",
                code: ErrorCodes.VariantNotNarrowed);
        }

        return _program.Through.Note(field, data.Variant(only)!);
    }

    public CkType VisitIndex(IndexExpression index)
    {
        var target = index.Target.Accept(this);
        var list = target as ListType
            ?? throw TypeParameter.Lacks(index.Target, target, "no `[index]`") ?? new DiagnosticException(index.Target.File, index.Target.Span,
                "only a List is read by `[index]` so far", "Index a value of type List<T, N>.");
        Expect(index.Index, _program.Int);
        var capacity = list.StoredCapacity;
        if (index.Index.Accept(_program.Known) is { } known && (known < 0 || known >= capacity))
        {
            throw new DiagnosticException(index.Index.File, index.Index.Span,
                $"index {known} is outside the declared size bound {capacity}",
                $"An index of {list} lies from 0 to {capacity - 1}.", code: ErrorCodes.IndexOutsideBound);
        }

        return _program.Types.Note(index, list.Element);
    }

    /// <summary>
    /// A value meets the type its place expects, the same at every place: a `let`, a result, a field, an argument, an
    /// element, a `with mut`. It is that type, or an integer that widens into it; a narrowing is written with `::<T>`.
    /// An expected literal, as <see cref="ExpectedLiterals"/> lists them, takes the expected type when it fits. A value
    /// that <paramref name="pins"/> a type parameter is exactly the type pinned: it never widens.
    /// </summary>
    private void Expect(Expression expression, CkType expected, bool pins = false)
    {
        var narrowed = Narrowed(expected);
        RequireExpected(expression, Fitted(expression, narrowed, pins) ?? expression.Accept(this), narrowed, pins);
    }

    /// <summary>A value of <paramref name="actual"/> meets <paramref name="expected"/>, narrowed by the type arms open now.</summary>
    private static void RequireExpected(Expression expression, CkType actual, CkType expected, bool pins = false)
    {
        if (Meets(actual, expected, pins))
        {
            return;
        }

        throw !pins && actual is IntegerType && expected is IntegerType
            ? new DiagnosticException(expression.File, expression.Span,
                $"this is {actual}, which narrows into {expected}, and a narrowing is written",
                $"Write `{Converted(expression)}::<{expected}>`, which checks the value at run time.",
                code: ErrorCodes.Mismatch)
            : new DiagnosticException(expression.File, expression.Span, $"this is {actual}, but {expected} is expected here",
                "Write a value of the expected type.", code: ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The text of <paramref name="expression"/> as the value a `::<T>` converts: in parentheses unless it is a name, a
    /// call, a field or an index read, a `::<T>`, or in parentheses already.
    /// </summary>
    private static string Converted(Expression expression)
    {
        var text = expression.File.Slice(expression.Span);
        return Places.Postfix(expression) || expression is CoercionExpression || ExpectedLiterals.Unwrap(expression) != expression
            ? text : $"({text})";
    }

    /// <summary>
    /// Whether a value of <paramref name="actual"/> meets <paramref name="expected"/>: it is it, or widens into it unless
    /// it <paramref name="pins"/> a type parameter.
    /// </summary>
    private static bool Meets(CkType actual, CkType expected, bool pins) =>
        actual == expected || !pins && actual is IntegerType from && expected is IntegerType into && from.WidensInto(into);

    /// <summary>
    /// A value meets a written `::<T>`, which converts within a class: an integer narrows there. An expected literal
    /// takes the target type when it fits, as in <see cref="Expect"/>.
    /// </summary>
    private void Coerce(Expression expression, CkType target)
    {
        var actual = Fitted(expression, target) ?? expression.Accept(this);
        if (actual == target)
        {
            return;
        }

        if (actual is IntegerType && target is IntegerType integer)
        {
            RequireHeld(expression, integer);
            return;
        }

        throw actual is ListType && target is ListType
            ? new DiagnosticException(expression.File, expression.Span, $"this {actual} does not convert into {target} yet", OpenBoundedConversion)
            : new DiagnosticException(expression.File, expression.Span, $"this is {actual}, which does not convert into {target}",
                "A conversion stays within one class: integers, truth, text, lists, or one record.", code: ErrorCodes.Mismatch);
    }

    /// <summary>When the compiler knows the value, the target type must hold it.</summary>
    private void RequireHeld(Expression expression, IntegerType target)
    {
        if (expression.Accept(_program.Known) is { } value)
        {
            KnownValues.Fit(value, target, expression);
        }
    }

    /// <summary>
    /// The type an expected literal takes from <paramref name="expected"/>, or the type an `if` or a `match` answers
    /// once its branches or arms took it; the parentheses around any of them take it too. Null for any other value,
    /// which its own type types. A branch that <paramref name="pins"/> a type parameter answers it only when it is it.
    /// </summary>
    private CkType? Fitted(Expression expression, CkType expected, bool pins = false)
    {
        var literal = ExpectedLiterals.Unwrap(expression);
        if (expected is FnType fn && literal is IfExpression or MatchExpression)
        {
            throw new DiagnosticException(literal.File, literal.Span,
                $"a parameter of type `{fn}` takes one lambda or one function, chosen where it is written, and this chooses at run time",
                "Pass one lambda that chooses inside, as in `n => if c { isEven(n) } else { isOdd(n) }`.");
        }

        var fitted = literal is IfExpression conditional ? Conditional(conditional, branch => Branch(branch, expected, pins))
            : literal is MatchExpression match ? Matched(match, branch => Branch(branch, expected, pins))
            : Fits(literal, expected) ? expected : null;
        if (fitted is null)
        {
            return null;
        }

        foreach (var layer in ExpectedLiterals.Layers(expression))
        {
            _program.Types.Note(layer, fitted);
        }

        return fitted;
    }

    /// <summary>
    /// The type of a branch or an arm of an `if` or a `match` that <see cref="Fitted"/> fits. In a type arm a value of
    /// the member <paramref name="expected"/> narrows to answers <paramref name="expected"/>: the arm `| i32 =&gt;` of a
    /// match on a `T` answers its i32 as T. An integer that widens into <paramref name="expected"/> answers it too,
    /// unless the branch <paramref name="pins"/> a type parameter.
    /// </summary>
    private CkType Branch(Expression branch, CkType expected, bool pins)
    {
        var type = Fitted(branch, expected, pins) ?? branch.Accept(this);
        return Meets(type, Narrowed(expected), pins) ? expected : type;
    }

    /// <summary>
    /// <paramref name="type"/> with each type parameter the type arms open now narrow replaced by its member, or
    /// <paramref name="type"/> itself outside every type arm.
    /// </summary>
    private CkType Narrowed(CkType type) => _scopes.NarrowedTypes is { } narrowing ? type.Accept(narrowing) : type;

    /// <summary>
    /// Whether <paramref name="literal"/> takes its type from <paramref name="expected"/>: an integer literal into an
    /// integer type, an operator over literals alone into an integer type it answers over operands of it, a variant named bare into its data type, a lambda or a function by its name into a parameter of
    /// type `Fn`, or a literal into a list.
    /// </summary>
    private bool Fits(Expression literal, CkType expected)
    {
        if (expected is IntegerType integer && literal is IntegerExpression number)
        {
            Number(number, integer);
            return true;
        }

        if (expected is IntegerType kept && ExpectedLiterals.Operator(literal) is { } application && _operatorResolver.Keeps(application, kept))
        {
            Applied(application, Operands(application, kept));
            return true;
        }

        if (expected is FnType fn && literal is LambdaExpression lambda)
        {
            Lambda(lambda, fn);
            return true;
        }

        if (expected is FnType contract && _scopes.Bound(literal) is { Name: { } name, Function: { } function })
        {
            Pass(name, function, contract);
            return true;
        }

        if (_program.Records.DataOf(expected) is not { } data)
        {
            return expected is ListType list && FitsList(literal, list);
        }

        if (_records.Variant(literal, data) is not { } variant)
        {
            return false;
        }

        Write(literal, variant);
        return true;
    }

    /// <summary>
    /// Whether <paramref name="literal"/> takes its type from <paramref name="list"/>: a list literal, a comprehension,
    /// or a string literal into a list of byte. A string literal is a list literal written in quotes: its bytes are the
    /// elements of a list of byte.
    /// </summary>
    private bool FitsList(Expression literal, ListType list)
    {
        if (literal is ComprehensionExpression comprehension)
        {
            Measure(comprehension, Comprehend(comprehension, list), list.Capacity);
            return true;
        }

        if (list.HoldsText && literal is StringExpression quoted)
        {
            Measure(literal, _program.Strings.Note(quoted, StringLiterals.Bytes(quoted.Literal, quoted.File)).Length, list.Capacity);
            return true;
        }

        if (literal is not ListExpression elements)
        {
            return false;
        }

        Measure(literal, elements.Elements.Count, list.Capacity);
        foreach (var element in elements.Elements)
        {
            Expect(element.Value, list.Element);
        }

        return true;
    }

    /// <summary>What a record or variant literal builds: its fields written, and the type it takes.</summary>
    private CkType Built(Expression literal, (CheckedRecord Built, CkType Type) built)
    {
        Write(literal, built.Built);
        return _program.Types.Note(literal, built.Type);
    }

    /// <summary>Every field a record or variant literal writes, each value fitted to its field's type.</summary>
    private void Write(Expression literal, CheckedRecord built)
    {
        foreach (var (value, type) in _records.Writes(literal, built))
        {
            Expect(value, type);
        }
    }

    /// <summary>
    /// A bare `List&lt;T&gt;` takes the measure of its literal. A comprehension measures one element per iteration of
    /// its `for`.
    /// </summary>
    private static void Measure(Expression literal, Int128 measure, int? bound)
    {
        if (measure > bound)
        {
            throw new DiagnosticException(literal.File, literal.Span,
                $"the value measures {measure} but its declared size bound is {bound}",
                $"Declare a bound of at least {measure}, or write fewer elements.", code: ErrorCodes.OverMeasure);
        }
    }

    /// <summary>
    /// `xs with mut xs ++ [a, b];` appends a and b to xs in place: the one spelling of an append. Each element is of the
    /// list's element type, and an append past the capacity raises at run time. `++` is the operator whose trait is the
    /// stdlib's `Concat`; no impl of it is delivered, so this statement is the one place it is read. Answers whether
    /// <paramref name="write"/> into a place of <paramref name="target"/> is an append, which it checks and notes.
    /// </summary>
    private bool Append(WithMutStatement write, CkType target)
    {
        if (target is not ListType list || write.Value is not BinaryExpression { Right: ListExpression added } concat
            || _operators.Declaration(concat).Trait?.Text != ConcatTrait)
        {
            return false;
        }

        concat.Left.Accept(this);
        if (!Places.Same(_program.Names, concat.Left, write.Target))
        {
            throw new DiagnosticException(concat.Left.File, concat.Left.Span,
                $"an append extends the list it writes, so `{concat.Left.File.Slice(concat.Left.Span)}` must be `{write.Target.File.Slice(write.Target.Span)}`",
                "Write the append as `xs with mut xs ++ [v];`.");
        }

        foreach (var element in added.Elements)
        {
            Expect(element.Value, list.Element);
        }

        _program.Appends.Note(write, added);
        return true;
    }

    /// <summary>
    /// The function a call reaches: a function of this module by its bare name, one of another module or an effect's
    /// provider by its path, or an impl's method by its trait's path or on a value. A method on a value finds its impl
    /// by <paramref name="receives"/>, the type of its receiver, typed already. Null when `x.len()` reads a list's
    /// live length.
    /// </summary>
    private ResolvedCall? Callee(CallExpression call, CkType? receives)
    {
        IReadOnlyList<Expression> arguments = [.. call.Arguments.Select(argument => argument.Value)];
        var path = call.Callee as PathExpression;
        if (path is not null && _traits.Reaches(path))
        {
            var resolved = TraitCalls.Receiver(path, call, arguments) is { } receiver
                ? _traits.Resolve(path, receiver, receiver.Accept(this), arguments)
                : _traits.Resolve(path, arguments);
            var trait = _program.Roster.Traits[path.Segments[0].Name.Text];
            _bound.Settle(path.Segments[0].Name, trait.Name);
            _bound.Settle(path.Segments[1].Name, trait.Methods.First(declared => declared.Name.Text == path.Segments[1].Name.Text).Name);
            return resolved;
        }

        if (call.Callee is FieldExpression method)
        {
            var resolved = _traits.Resolve(method, receives!, arguments);
            if ((resolved?.Declared?.Method ?? (resolved?.Given is not null ? resolved.Function : null)) is { } declared)
            {
                _bound.Note(method.Name, declared.Name);
            }

            return resolved;
        }

        if (path is not null && path.Segments.All(segment => segment.Arguments is null))
        {
            return _paths.Resolve(path, arguments);
        }

        var named = _scopes.Bound(call.Callee);
        if (named.Name is not { } callee)
        {
            throw new DiagnosticException(call.File, call.Callee.Span,
                $"a call is not delivered in programs yet through `{call.File.Slice(call.Callee.Span)}`",
                "Call a function by its name, as in `add(a, b)`, or by its path, as in `Util::double(4)`.");
        }

        var function = Scopes.Required(named).Function
            ?? throw new DiagnosticException(callee.File, callee.Span, $"`{callee.Name.Text}` is not a function",
                "Call a function this module declares.");
        _bound.Scoped(callee.Name, function.Name);
        return new ResolvedCall(function, null, arguments, 0);
    }

    /// <summary>
    /// One value per parameter, each fitted to its parameter's type the way a `let` fits its value, except a receiver,
    /// whose type found the callee. A generic callee's type parameters are pinned first, each by the type of the value
    /// its parameter takes, typed by itself and exactly the type its parameter is there: a value a bare type parameter
    /// takes is exactly the type the first one pinned, never widened into it. An untyped integer literal a bare type
    /// parameter takes waits for the values that are not literals: it is fitted at the type they pin, on either side,
    /// and pins the parameter to Int only where no other value does. Every other value is then fitted at the pinned
    /// types. A trait method's value of the trait's type parameter, which its receiver pinned, is exactly that
    /// type too. Answers the type each type parameter is pinned to.
    /// </summary>
    private IReadOnlyList<CkType> FitArguments(CallExpression call, ResolvedCall callee)
    {
        var function = callee.Function;
        var parameters = function.Signature.Parameters.Parameters;
        RequireArity(call, function.Name.Text, parameters.Count, callee.Arguments.Count);
        var fitted = callee.Arguments.Zip(parameters.Select(_program.Stored.Of)).Skip(callee.Typed);
        var pinned = new CkType?[_resolver.TypeParameters(function).Count];
        if (pinned.Length == 0)
        {
            foreach (var ((argument, declared), index) in fitted.Select((pair, index) => (pair, index + callee.Typed)))
            {
                Expect(argument, declared, callee.Pins(index));
            }

            return [];
        }

        foreach (var (argument, declared) in callee.Arguments.Zip(parameters.Select(_program.Stored.Of)).Take(callee.Typed))
        {
            Substitution.Pin(declared, _program.Types.Of(argument), pinned);
        }

        var unpinning = new List<(Expression Argument, CkType Declared)>();
        var literals = new List<(Expression Argument, TypeParameter Reached)>();
        foreach (var (argument, declared) in fitted)
        {
            if (Substitution.Reached(declared) is not { } reached)
            {
                unpinning.Add((argument, declared));
            }
            else if (declared == reached && ExpectedLiterals.LiteralsAlone(argument))
            {
                literals.Add((argument, reached));
            }
            else
            {
                Pin(argument, declared, reached, function, pinned);
            }
        }

        foreach (var (argument, reached) in literals)
        {
            if (pinned[reached.Index] is { } type)
            {
                Expect(argument, type, pins: true);
            }
            else
            {
                Pin(argument, reached, reached, function, pinned);
            }
        }

        foreach (var (argument, declared) in unpinning)
        {
            Expect(argument, Substitution.Of(declared, function, pinned));
        }

        return [.. pinned.Select(type => type ?? throw new InvalidOperationException(
            $"a call to `{function.Name.Text}` left a type parameter unpinned, which its declaration was checked to forbid"))];
    }

    /// <summary>
    /// <paramref name="argument"/>, typed by itself, pins the type parameter <paramref name="reached"/> that
    /// <paramref name="declared"/> reaches, and is exactly the type its parameter is once pinned.
    /// </summary>
    private void Pin(Expression argument, CkType declared, TypeParameter reached, FnDecl function, CkType?[] pinned)
    {
        var actual = argument.Accept(this);
        Substitution.Pin(declared, actual, pinned);
        RequireExpected(argument, actual, Narrowed(Substitution.Of(declared, function, pinned)), pins: declared == reached);
        RequireAdmitted(argument, reached, pinned[reached.Index]!);
    }

    /// <summary>A call pins <paramref name="parameter"/> through <paramref name="argument"/> to a type its guard admits.</summary>
    private void RequireAdmitted(Expression argument, TypeParameter parameter, CkType pinned)
    {
        if (parameter.Refuses(argument, pinned, _program.Roster, Given) is { } refusal)
        {
            throw refusal;
        }
    }

    /// <summary>The traits <paramref name="parameter"/> has where the checker reads now.</summary>
    private IReadOnlyList<TraitDecl> Given(TypeParameter parameter) => _scopes.Narrowing.Given(parameter, _program.Narrower, _program.Roster);

    private static void RequireArity(CallExpression call, string callee, int declared, int found)
    {
        if (found != declared)
        {
            throw new DiagnosticException(call.File, call.Span, $"expected {Plural.Of(declared, Argument)}, found {found}",
                $"`{callee}` declares {Plural.Of(declared, Argument)}; pass one per parameter.", code: ErrorCodes.Arity);
        }
    }

    /// <summary>
    /// `keep(n)`, a call to <paramref name="parameter"/> of type <paramref name="fn"/>: one value per parameter of
    /// fn, each fitted the way a function's argument is, and the call answers fn's result. Lowering lowers the body of
    /// the lambda bound to the parameter there.
    /// </summary>
    private CkType Apply(CallExpression call, NameExpression callee, Parameter parameter, FnType fn)
    {
        RequireArity(call, callee.Name.Text, fn.Parameters.Count, call.Arguments.Count);
        _program.Names.Note(callee, parameter);
        _bound.Scoped(callee.Name, parameter.Name);
        foreach (var (argument, type) in call.Arguments.Zip(fn.Parameters))
        {
            Expect(argument.Value, type);
        }

        _program.Calls.Defer(call, new Deferral(_scopes.Caller!, parameter), _scopes);
        return _program.Types.Note(call, fn.Result);
    }

    /// <summary>
    /// A lambda passed to a parameter of type <paramref name="fn"/>: one parameter per parameter of fn, each of its
    /// type, written or taken from fn, and a body that answers fn's result. Its scope is fenced: the lambda reads the
    /// scopes around it and never writes them.
    /// </summary>
    private void Lambda(LambdaExpression lambda, FnType fn)
    {
        FunctionDeclarations.RequireOnce(LambdaOwner, lambda.Parameters);
        if (lambda.Parameters.Count != fn.Parameters.Count)
        {
            throw new DiagnosticException(lambda.File, lambda.Span,
                $"this lambda takes {Plural.Of(lambda.Parameters.Count, LambdaParameter)}, but it is passed as `{fn}`",
                $"Write one parameter per parameter of `{fn}`.", code: ErrorCodes.Arity);
        }

        _scopes.Fence(lambda);
        foreach (var (parameter, type) in lambda.Parameters.Zip(fn.Parameters))
        {
            Bind(parameter, type, $"`{fn}`", LambdaTypeHelp);
        }

        Open(lambda.Body);
        Expect(Tail(lambda.Body, LambdaWithoutValue), fn.Result);
        _scopes.Pop();
        _scopes.Pop();
    }

    /// <summary>
    /// A function passed by its <paramref name="name"/> to a parameter of type <paramref name="fn"/>: each of its
    /// parameter types and its result are exactly fn's, since a size is part of a type. No pointer exists: a call to
    /// the parameter calls the function, which the call graph notes once every function is read.
    /// </summary>
    private void Pass(NameExpression name, FnDecl function, FnType fn)
    {
        var signature = new FnType([.. function.Signature.Parameters.Parameters.Select(_program.Stored.Of)],
            _program.Results.Of(function));
        if (signature != fn)
        {
            throw new DiagnosticException(name.File, name.Span,
                $"`{name.Name.Text}` is `{signature}`, but it is passed as `{fn}`",
                "Pass a function whose parameter and result types are exactly those of the `Fn`, or a lambda that converts.",
                code: ErrorCodes.Mismatch);
        }

        _program.Names.Note(name, function);
        _bound.Scoped(name.Name, function.Name);
    }

    /// <summary>
    /// Binds a parameter of a lambda or a match arm to <paramref name="type"/>, which <paramref name="source"/>
    /// passes it. A type it writes must be that type, or it is refused with <paramref name="help"/>.
    /// </summary>
    private void Bind(Parameter parameter, CkType type, string source, string help)
    {
        var written = parameter.Type is { } declared ? Written.ResolveStored(declared) : type;
        if (written != type)
        {
            throw new DiagnosticException(parameter.File, parameter.Type!.Span,
                $"this parameter is {written}, but {source} passes {type}",
                help, code: ErrorCodes.Mismatch);
        }

        Declare(parameter, type);
    }

    /// <summary>Binds <paramref name="parameter"/> to <paramref name="type"/>, whose written type is already checked.</summary>
    private void Declare(Parameter parameter, CkType type)
    {
        _bound.Declare(parameter.Name);
        _program.Stored.Note(parameter, type);
        _scopes.Bind(parameter.Name, parameter);
    }

    /// <summary>
    /// Opens the scope of a `for` clause, its iterable typed first, and answers the most iterations it takes, null when
    /// only each instance of a bare `List` knows it.
    /// </summary>
    private Int128? Enter(ForClause clause) => _loops.Enter(clause, clause.Iterable.Accept(this));

    /// <summary>
    /// A comprehension into <paramref name="list"/>: its filter is a Bool, and its body ends with the element it
    /// writes, fitted to the list's element type. A filter known false makes the body's calls no call sites, and an
    /// `is` test narrows the body as it narrows an `if`. It answers the most elements it writes, at most one per
    /// iteration, which a list only one instance of a bare `List` measures is refused for.
    /// </summary>
    private Int128 Comprehend(ComprehensionExpression comprehension, ListType list)
    {
        var bound = Enter(comprehension.Clause) ?? throw new DiagnosticException(comprehension.Clause.Iterable.File, comprehension.Clause.Iterable.Span,
            $"`{comprehension.File.Slice(comprehension.Clause.Iterable.Span)}` is a `{_program.Types.Of(comprehension.Clause.Iterable)}`, which is {ListType.ListName}, and only each instance knows how many elements it holds, so {list} may not hold them all",
            $"Match on its type first, as in `| {ListType.ListName}<i64, 8> => …`, and write the comprehension in the arm.");
        var choice = comprehension.Choice;
        RequireTruth(choice.Condition);
        Open(choice.Then, Dead(choice) != choice.Then, choice);
        Expect(Tail(choice.Then, BodyWithoutValue), list.Element);
        _scopes.Pop();
        _scopes.Pop();
        return bound;
    }

    /// <summary>An `if` whose value is unused needs no `else`, and none of its branches answers a value.</summary>
    private void Valueless(IfExpression conditional)
    {
        var choice = conditional.Choice;
        RequireTruth(choice.Condition);
        var dead = Dead(choice);
        Valueless(choice.Then, choice.Then != dead, choice);
        if (choice.Otherwise is { } otherwise)
        {
            Valueless(otherwise, otherwise != dead, choice);
        }
    }

    /// <summary>
    /// A block whose value is unused, a loop body, a branch or an arm, ends with no expression but an `if` or a
    /// `match` whose value is unused.
    /// </summary>
    private void Valueless(Block block, bool live = true, Choice? choice = null)
    {
        Open(block, live, choice);
        if (block.Tail is IfExpression conditional)
        {
            Valueless(conditional);
        }
        else if (block.Tail is MatchExpression match)
        {
            Valueless(match);
        }
        else if (block.Tail is not null)
        {
            throw new DiagnosticException(block.Tail.File, block.Tail.Span,
                "this block has no value, so it cannot end with an expression",
                "Write the expression as a statement, or move it out of the block.");
        }

        _scopes.Pop();
    }

    /// <summary>
    /// An `if` whose value is used: it needs an `else`, and every branch answers a value of the type the first one
    /// answers, each value typed by <paramref name="value"/>: by itself, or against the type the `if`'s place expects.
    /// </summary>
    private CkType Conditional(IfExpression conditional, Func<Expression, CkType> value)
    {
        RequireTruth(conditional.Choice.Condition);
        return conditional.Choice.Otherwise is null
            ? throw new DiagnosticException(conditional.File, conditional.IfWord.Span,
                "this `if` has no `else`, so it has no value when its condition is false",
                "Write an `else` branch, or use the `if` where its value is unused.", code: ErrorCodes.NotExhaustive)
            : Conditional(conditional.Choice, value);
    }

    /// <summary>
    /// The branches of <paramref name="choice"/>, whose condition is checked and which has an `else`: each answers a
    /// value typed by <paramref name="value"/>, of the type the first one answers. A branch a known condition rules
    /// out is dead, and a call in it is no call site.
    /// </summary>
    private CkType Conditional(Choice choice, Func<Expression, CkType> value)
    {
        var otherwise = choice.Otherwise!;
        var dead = Dead(choice);
        var type = Valued(choice.Then, choice.Then != dead, value, choice: choice);
        var other = Valued(otherwise, otherwise != dead, value, choice: choice);
        var at = otherwise.Tail!;
        return other == type ? type : throw new DiagnosticException(at.File, at.Span,
            $"this branch answers {other}, but the first branch answers {type}",
            "Make every branch of the `if` answer a value of one type.", code: ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The type a branch of an `if` or an arm of a `match` whose value is used answers: its statements first, then its
    /// tail, which <paramref name="value"/> types; one without a tail is refused with <paramref name="missing"/>.
    /// </summary>
    private CkType Valued(Block block, bool live, Func<Expression, CkType> value, string missing = BranchWithoutValue,
        Choice? choice = null)
    {
        Open(block, live, choice);
        var type = value(Tail(block, missing));
        _scopes.Pop();
        return type;
    }

    /// <summary>A `match` whose value is unused: none of its arms answers a value.</summary>
    private void Valueless(MatchExpression match) => Arms(match, (body, live) => Valueless(body, live));

    /// <summary>
    /// A `match` whose value is used: every arm answers a value of the type the first one answers, each value typed by
    /// <paramref name="value"/>: by itself, or against the type the match's place expects.
    /// </summary>
    private CkType Matched(MatchExpression match, Func<Expression, CkType> value)
    {
        var types = new List<CkType>();
        Arms(match, (body, live) => types.Add(Valued(body, live, value, ArmWithoutValue)));
        var (other, at) = types.Zip(match.Arms).FirstOrDefault(arm => arm.First != types[0]);
        return other is null ? types[0] : throw new DiagnosticException(at.File, at.Body.Tail!.Span,
            $"this arm answers {other}, but the first arm answers {types[0]}",
            "Make every arm of the `match` answer a value of one type.", code: ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Each arm of <paramref name="match"/>, written and checked like a lambda: its pattern is its parameter. Every
    /// pattern is checked against the subject's type first, and together they must cover it. Then each body runs
    /// through <paramref name="body"/> in a scope that binds its pattern's names, read only, and that each arm narrows
    /// by <see cref="RuleOut"/>. The scope is not fenced: an arm runs in place, so it writes what its block may write,
    /// except a name the subject reads while its names bind the subject's place. A
    /// known subject leaves every arm but the one it takes dead, and a call there is no call site. An arm with a `where`
    /// also assumes its test, and since the test may fail, it covers nothing and rules nothing out of the arms after it;
    /// an arm after it that it <see cref="CheckedProgram.Covers"/> assumes its test failed.
    /// </summary>
    private void Arms(MatchExpression match, Action<Block, bool> body)
    {
        var subject = match.Subject.Accept(this);
        var narrowed = Narrows(match.Subject, subject);
        var patterns = new MatchPatterns(match, subject, _program.Records.DataOf(subject), _program.Variants, _program.Narrower, Written,
            RuledOut(narrowed), _program.Roster.Traits);
        var binds = match.Arms.Select(arm => Pattern(arm, subject, patterns)).ToList();
        patterns.Complete();
        var picked = _program.Picks(match, out var taken);
        var tested = TypeParameter.Testing(subject);
        var before = new List<object>();
        foreach (var (arm, names) in match.Arms.Zip(binds))
        {
            if (names.Count == 0)
            {
                _scopes.Push();
            }
            else
            {
                _scopes.Match(match.Subject);
            }

            var named = _program.Case(arm.Pattern);
            if (narrowed is { } narrowing)
            {
                RuleOut(narrowing, before, arm.Pattern);
            }

            if (named is not null && arm.Where is null)
            {
                before.Add(named);
            }

            if (tested is not null)
            {
                foreach (var earlier in match.Arms.TakeWhile(earlier => earlier != arm).Where(earlier => earlier.Where is null))
                {
                    _scopes.Assume(new TypeTest(earlier.Pattern, tested, false));
                }

                _scopes.Assume(new TypeTest(arm.Pattern, tested, true));
            }

            foreach (var earlier in match.Arms.TakeWhile(earlier => earlier != arm).Where(earlier => _program.Covers(earlier.Pattern, arm.Pattern)))
            {
                if (earlier.Where is { } failed)
                {
                    _scopes.Assume(_program.Tests.Of(failed) with { Holds = false });
                }
            }

            if (arm.Where is { } where)
            {
                _scopes.Assume(_program.Tests.Of(where));
            }

            foreach (var (parameter, type) in names)
            {
                // The pattern checked the type its own binding writes, which may name a variant rather than a type.
                if (parameter == arm.Pattern.Bare)
                {
                    Declare(parameter, type);
                }
                else
                {
                    Bind(parameter, type, MatchSource, ArmTypeHelp);
                }
            }

            body(arm.Body, !picked || arm == taken);
            _scopes.Pop();
        }
    }

    /// <summary>
    /// Each name <paramref name="pattern"/> binds of <paramref name="subject"/>, with its type, read in order by
    /// <paramref name="patterns"/>: an integer, which fits the subject as a `let`'s value fits its type, binds none, a
    /// variant, named bare or by a path through the subject's type, the values it names, and a binding with its type
    /// the whole value or the variant its type names.
    /// </summary>
    private IReadOnlyList<(Parameter Binding, CkType Type)> Pattern(MatchArm arm, CkType subject, MatchPatterns patterns)
    {
        var pattern = arm.Pattern;
        var tested = arm.Where is { } where && Tested(where);
        if (pattern.Literal is { } literal)
        {
            if (subject is not IntegerType)
            {
                throw new DiagnosticException(literal.File, literal.Span,
                    $"an integer pattern matches a number, and this match is on {subject}",
                    $"Match its variants, or bind the whole value with its type, as in `| n: {subject} =>`.", code: ErrorCodes.Mismatch);
            }

            Expect(literal, subject);
            patterns.Literal(pattern, _program.Known.Literals.Of(literal), tested);
            return [];
        }

        return patterns.Binds(pattern, tested);
    }

    /// <summary>
    /// The test the `where` of an arm writes, `where T is Area`: one guard of a type parameter here, guarded or not, read
    /// as a function's guard is, whose narrower guard decides it in each specialisation. Answers true.
    /// </summary>
    private bool Tested(WhereClause where)
    {
        if (where.Guards is not [var guard])
        {
            throw new DiagnosticException(where.File, where.Guards[1].Span, "an arm's `where` tests one type parameter",
                "Test one type parameter per arm, joining its traits with `and`, as in `where T is Area and Sides`.");
        }

        var (parameter, narrower) = Written.Test(guard, _program.Roster.Traits);
        _program.Narrower.Note(where, narrower);
        _program.Calls.Test(_program.Tests.Note(where, new TypeTest(where, parameter, true)), _scopes);
        return true;
    }

    /// <summary>The tail of a block whose value is used; one without a tail is refused with <paramref name="missing"/>.</summary>
    private static Expression Tail(Block block, string missing) => block.Tail ?? throw new DiagnosticException(block.File,
        block.Close?.Span ?? block.Span, missing, "End it with an expression, without a `;`.");

    /// <summary>
    /// Opens the scope of a block, which the caller pops, and checks its statements. A call in a block that is not
    /// <paramref name="live"/> is no call site. A branch of a <paramref name="choice"/> is narrowed by every type test
    /// its condition proves there, as `s is P &amp;&amp; t is Q` proves both in its then.
    /// </summary>
    private void Open(Block block, bool live = true, Choice? choice = null)
    {
        _scopes.Push(live);
        if (choice is not null)
        {
            foreach (var (test, holds) in CheckedProgram.Facts(choice.Condition, block == choice.Then))
            {
                Narrow(test, holds);
            }
        }

        CheckStatements(block.Statements);
    }

    /// <summary>
    /// Narrows the subject of <paramref name="test"/> in the branch read now, where the test <paramref name="holds"/>
    /// or not, as the two arms `| P =&gt;` and `| _ =&gt;` after it narrow: `not` swaps them.
    /// </summary>
    private void Narrow(IsExpression test, bool holds)
    {
        if (Narrows(test.Subject, _program.Types.Of(test.Subject)) is { } narrowing)
        {
            var first = holds != test.Negated;
            RuleOut(narrowing, first ? [] : [_program.Case(test.Pattern)!], first ? test.Pattern : null);
        }

        if (TypeParameter.Testing(_program.Types.Of(test.Subject)) is { } tested)
        {
            _scopes.Assume(new TypeTest(test.Pattern, tested, holds != test.Negated));
        }
    }

    /// <summary>
    /// The one narrowing rule. An arm rules out of its subject, in the scope read now, the cases the arms before it
    /// name, <paramref name="before"/>, and every other case when its pattern <paramref name="naming"/> names one, which
    /// a type parameter then is. A branch of `if s is P` is the two-arm case: its then is the arm `| P =&gt;`, and its else
    /// the `| _ =&gt;` after it.
    /// </summary>
    private void RuleOut((object Subject, IEnumerable<object> Cases) narrowing, IEnumerable<object> before, MatchPattern? naming)
    {
        var named = naming is null ? null : _program.Case(naming);
        _scopes.RuleOut(narrowing.Subject, named is null ? before : before.Concat(narrowing.Cases.Where(other => !other.Equals(named))),
            naming is null ? null : _program.Member(naming));
    }

    /// <summary>
    /// What a test or a match on <paramref name="subject"/> of <paramref name="type"/> narrows, with every case it has:
    /// a guarded type parameter, or the declaration of a data value's name whose value never changes; null for
    /// anything else.
    /// </summary>
    private (object Subject, IEnumerable<object> Cases)? Narrows(Expression subject, CkType type)
    {
        var data = _program.Records.DataOf(type);
        var guard = TypeParameter.Guarding(type);
        var narrowed = (object?)guard ?? (data is null ? null : Binding.Of(ExpectedLiterals.Unwrap(subject), _program.Names.Of).Fixed);
        return narrowed is null ? null : (narrowed, MatchPatterns.Cases(data, guard) ?? []);
    }

    /// <summary>The cases the tests around rule out of what <paramref name="narrowed"/> narrows, none where it is null.</summary>
    private IReadOnlySet<object> RuledOut((object Subject, IEnumerable<object> Cases)? narrowed) =>
        narrowed is { } narrowing ? _scopes.RuledOut(narrowing.Subject) : ImmutableHashSet<object>.Empty;

    /// <summary>The branch of <paramref name="choice"/> that never runs, or null; a call in it is no call site.</summary>
    private Block? Dead(Choice choice) =>
        !_program.Picks(choice, out var taken) ? null : taken == choice.Then ? choice.Otherwise : choice.Then;

    /// <summary>The condition of an `if` or a `while` is a Bool; nothing else converts into one.</summary>
    private void RequireTruth(Expression condition)
    {
        var type = condition.Accept(this);
        if (type != _program.Bool)
        {
            throw new DiagnosticException(condition.File, condition.Span, $"this condition is {type}, but a condition is a Bool",
                "Write a comparison, as in `n > 0`.", code: ErrorCodes.ConditionNotBool);
        }
    }
}
