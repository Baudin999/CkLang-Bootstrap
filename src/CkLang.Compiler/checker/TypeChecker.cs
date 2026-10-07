using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the declarations and statements of a parsed project. It creates the program it hands on and the parts that
/// fill it: the typer reads expressions, and the expected types fit a value to the type its place expects. It stops at
/// the first error.
/// </summary>
public sealed class TypeChecker : IStatementVisitor
{
    /// <summary>The type an integer literal takes, which Types.ck declares.</summary>
    private const string IntName = "Int";

    private const string BranchWithoutValue = "this branch ends without a value, and the `if` answers one";
    private const string BodyWithoutValue = "this body ends without a value, and a comprehension writes one element per iteration";

    private readonly CheckedProgram _program;
    private readonly List<CheckedLocal> _locals;
    private readonly Scopes _scopes = new();
    private readonly TypeResolver _resolver;
    private readonly ExpressionTyper _typer;
    private readonly ExpectedTypes _expected;
    private readonly Effects _effects;
    private readonly ForLoops _loops;
    private readonly AppendStatements _appends;

    private readonly IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> _modules;

    private TypeChecker(CheckedProgram program, List<CheckedLocal> locals, TypeResolver resolver, TraitRoster roster,
        OperatorTable operators, IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> modules, Effects effects)
    {
        _program = program;
        _locals = locals;
        _resolver = resolver;
        _effects = effects;
        _modules = modules;
        RecordLiterals? records = null;
        _expected = new ExpectedTypes(program, Type, Comprehend, Conditional, (literal, data) => records!.Fits(literal, data));
        records = new RecordLiterals(program, resolver, _scopes, _expected);
        _loops = new ForLoops(program, _scopes, Type);
        _appends = new AppendStatements(program, operators, _expected, Type);
        _typer = new ExpressionTyper(program, _scopes, resolver, new OperatorResolver(roster, operators, resolver), _expected,
            records, new Paths(modules, effects), new TraitCalls(roster, Type), conditional => Conditional(conditional, Type));
    }

    /// <summary>
    /// Checks a program against the stdlib units: their leaves and aliases are its types, and their impls with the
    /// program's answer its operators, which <paramref name="operators"/> maps by glyph, and its trait calls. One resolver reads the types of both, so a record may not take
    /// a stdlib type's name. `Int` and `Bool`, the types every program needs, must be among them; a missing one is
    /// reported at <paramref name="types"/>, the unit that declares the stdlib's types. Every effect resolves to its
    /// provider by <paramref name="configuration"/>.
    /// </summary>
    public static CheckedProgram Check(IReadOnlyList<SourceFile> files, IReadOnlyList<SourceFile> stdlib, SourceFile types,
        OperatorTable operators, Configuration configuration)
    {
        var items = files.SelectMany(file => file.Items).ToList();
        ProgramItems.Require(items);
        var effects = new Effects(files, configuration);
        var declarations = items.OfType<RecordDecl>().ToList();
        var unions = items.OfType<DataDecl>().ToList();
        var stdlibTypes = StdlibTypes.Of(stdlib);
        var resolver = new TypeResolver(RecordDeclarations.Names(declarations, unions, stdlibTypes), stdlibTypes);
        var roster = TraitRoster.Of(stdlib, files, stdlibTypes, operators, resolver);
        var records = new RecordSet([.. declarations.Select(declaration => RecordDeclarations.Resolve(declaration, resolver))],
            [.. unions.Select(union => RecordDeclarations.Resolve(union, resolver))]);
        var integer = resolver.Required(IntName, types) as IntegerType
            ?? throw new DiagnosticException(types.File, types.Module.Name.Span, $"the stdlib's `{IntName}` is not an integer type",
                $"Declare `{IntName}` as an alias of an integer leaf.", code: ErrorCodes.UnknownType);
        var truth = resolver.Required(BoolType.BoolName, types);
        var locals = new List<CheckedLocal>();
        var reached = new NodeTable<BinaryExpression, ResolvedOperator>();
        var names = new NodeTable<NameExpression, Node>();
        var program = new CheckedProgram(records, locals, new(), new(), new(), reached, names, new(), new CallGraph(),
            new KnownValues(reached, new(), names), new(), new(), new(), integer, truth);
        FunctionDeclarations.Signatures(items.OfType<FnDecl>()
            .Concat(items.OfType<EffectDecl>().SelectMany(effect => effect.Operations))
            .Concat(items.OfType<ImplDecl>().SelectMany(impl => impl.Methods)), program, resolver);
        var modules = FunctionDeclarations.Modules(files);
        effects.RequireProviders(modules, resolver);
        var checker = new TypeChecker(program, locals, resolver, roster, operators, modules, effects);
        foreach (var file in files)
        {
            checker.CheckFile(file);
        }

        program.Calls.RequireAcyclic();
        return program;
    }

    public void VisitLet(LetStatement let)
    {
        var type = _resolver.ResolveStored(let.Type);
        _expected.Coerce(let.Value, type);
        _program.Stored.Note(let, type);
        _scopes.Bind(let.Name, let);
        _locals.Add(new CheckedLocal(_program.Calls.Caller!, let));
    }

    public void VisitWithMut(WithMutStatement write)
    {
        var root = Places.Root(write.Target);
        var declaration = _scopes.Find(root);
        if (declaration is Parameter)
        {
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is a parameter, so `with mut` cannot write it; a parameter is read only",
                "Build the new value in a `let mut` local of this function and return it.");
        }

        if (declaration is not LetStatement { Mut: not null })
        {
            var type = Type(root);
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is not declared `mut`, so `with mut` cannot write it",
                $"Declare it as `let mut {root.Name.Text}: {type} = ...;`.");
        }

        var target = Type(write.Target);
        _loops.RequireNotIterated(write.Target);
        if (!_appends.Check(write, target))
        {
            _expected.Expect(write.Value, target);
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

    public void VisitFor(ForStatement loop)
    {
        _loops.Enter(loop.Clause);
        Valueless(loop.Body);
        _loops.Leave();
    }

    /// <summary>
    /// A comprehension's filter is a Bool, and its body ends with the element it writes, which
    /// <paramref name="element"/> fits to the destination's element type. A filter known false makes the body's calls
    /// no call sites. It answers the most elements it writes.
    /// </summary>
    private Int128 Comprehend(ComprehensionExpression comprehension, Func<Expression, CkType> element)
    {
        var bound = _loops.Enter(comprehension.Clause);
        var choice = comprehension.Choice;
        RequireTruth(choice.Condition);
        Valued(choice.Then, Dead(choice) != choice.Then, element, BodyWithoutValue);
        _loops.Leave();
        return bound;
    }

    /// <summary>An `if` whose value is unused needs no `else`, and none of its branches answers a value.</summary>
    private void Valueless(IfExpression conditional)
    {
        var choice = conditional.Choice;
        RequireTruth(choice.Condition);
        var dead = Dead(choice);
        Valueless(choice.Then, choice.Then != dead);
        if (choice.Otherwise is { } otherwise)
        {
            Valueless(otherwise, otherwise != dead);
        }
    }

    /// <summary>
    /// A block whose value is unused, a loop body or a branch, ends with no expression but an `if`. A call in a block
    /// that is not <paramref name="live"/> is no call site.
    /// </summary>
    private void Valueless(Block block, bool live = true)
    {
        _scopes.Push();
        var was = _program.Calls.Live;
        _program.Calls.Live &= live;
        CheckStatements(block.Statements);
        if (block.Tail is IfExpression conditional)
        {
            Valueless(conditional);
        }
        else if (block.Tail is not null)
        {
            throw new DiagnosticException(block.Tail.File, block.Tail.Span,
                "this block has no value, so it cannot end with an expression",
                "Write the expression as a statement, or move it out of the block.");
        }

        _program.Calls.Live = was;
        _scopes.Pop();
    }

    /// <summary>
    /// An `if` whose value is used: it needs an `else`, and every branch answers a value of the type the first one
    /// answers, each value typed by <paramref name="value"/>.
    /// </summary>
    private CkType Conditional(IfExpression conditional, Func<Expression, CkType> value)
    {
        var choice = conditional.Choice;
        RequireTruth(choice.Condition);
        var otherwise = choice.Otherwise ?? throw new DiagnosticException(conditional.File, conditional.IfWord.Span,
            "this `if` has no `else`, so it has no value when its condition is false",
            "Write an `else` branch, or use the `if` where its value is unused.", code: ErrorCodes.IfWithoutElse);
        var dead = Dead(choice);
        var type = Valued(choice.Then, choice.Then != dead, value, BranchWithoutValue);
        var other = Valued(otherwise, otherwise != dead, value, BranchWithoutValue);
        var at = otherwise.Tail!;
        return other == type ? type : throw new DiagnosticException(at.File, at.Span,
            $"this branch answers {other}, but the first branch answers {type}",
            "Make every branch of the `if` answer a value of one type.", code: ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The type a block whose value is used answers, a branch or a comprehension's body: its statements first, then
    /// its tail, which <paramref name="tail"/> types. One without a tail is refused with <paramref name="missing"/>.
    /// </summary>
    private CkType Valued(Block block, bool live, Func<Expression, CkType> tail, string missing)
    {
        _scopes.Push();
        var was = _program.Calls.Live;
        _program.Calls.Live &= live;
        CheckStatements(block.Statements);
        var value = block.Tail ?? throw new DiagnosticException(block.File, block.Close!.Span, missing,
            "End it with an expression, without a `;`.");
        var type = tail(value);
        _program.Calls.Live = was;
        _scopes.Pop();
        return type;
    }

    /// <summary>The branch of <paramref name="choice"/> that never runs, or null; a call in it is no call site.</summary>
    private Block? Dead(Choice choice) =>
        !_program.Known.Picks(choice, out var taken) ? null : taken == choice.Then ? choice.Otherwise : choice.Then;

    /// <summary>The condition of an `if` or a `while` is a Bool; nothing else converts into one.</summary>
    private void RequireTruth(Expression condition)
    {
        var type = Type(condition);
        if (type != _program.Bool)
        {
            throw new DiagnosticException(condition.File, condition.Span, $"this condition is {type}, but a condition is a Bool",
                "Write a comparison, as in `n > 0`.", code: ErrorCodes.ConditionNotBool);
        }
    }

    /// <summary>The type of an expression, which the typer reads; the expected types reach the typer through it.</summary>
    private CkType Type(Expression expression) => expression.Accept(_typer);

    private void CheckItem(Item item)
    {
        if (item is ConstDecl constant)
        {
            _expected.Expect(constant.Value, _resolver.Resolve(constant.Type));
        }
        else if (item is FnDecl fn)
        {
            CheckFn(fn);
        }
        else if (item is ImplDecl impl)
        {
            foreach (var method in impl.Methods)
            {
                CheckFn(method);
            }
        }
    }

    /// <summary>The functions of a file's module are its outermost scope, so a call may name one declared later.</summary>
    private void CheckFile(SourceFile file)
    {
        _scopes.Push();
        foreach (var fn in _modules[file.Module.Name.Text])
        {
            _scopes.Bind(fn.Name, fn);
        }

        foreach (var item in file.Items)
        {
            CheckItem(item);
        }

        _scopes.Pop();
    }

    private void CheckFn(FnDecl fn)
    {
        var returns = _program.Results.Of(fn);
        var body = fn.Body!;
        var tail = body.Tail ?? throw new DiagnosticException(body.File, body.Span,
            $"`{fn.Name.Text}` returns {returns}, but its body ends without a value",
            "End the body with an expression of the return type, without a `;`.");
        _program.Calls.Caller = fn;
        _scopes.Push();
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            _scopes.Bind(parameter.Name, parameter);
        }

        CheckStatements(body.Statements);
        _expected.Expect(tail, returns);
        _scopes.Pop();
        EffectRows.Require(fn, _program.Calls.From(fn), _effects);
        _program.Calls.Caller = null;
    }

    private void CheckStatements(IEnumerable<Statement> statements)
    {
        foreach (var statement in statements)
        {
            statement.Accept(this);
        }
    }
}
