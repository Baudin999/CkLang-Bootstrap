using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// Builds the HIR of parsed files in one visit over the AST, removing every piece of syntactic sugar, so the checker
/// reads one small language:
/// <list type="bullet">
/// <item>parentheses go, and the expression inside holds the outermost pair in its <see cref="HirExpression.Parens"/>;</item>
/// <item>`for` and `while` are each a <see cref="HirLoop"/>, and a comprehension is a <see cref="HirCollect"/> whose
/// loop runs its filter as an `if` statement around a <see cref="HirYield"/> of its body's value, and without a filter
/// no `if` at all;</item>
/// <item>`mut p with { a: x }` is a <see cref="HirUpdate"/>;</item>
/// <item>`target = value` is the write `mut target with value` is;</item>
/// <item>an `if` or a `match` at the end of a block that answers no value, a loop body or a branch or arm of an `if`
/// or `match` statement, is a statement;</item>
/// <item>`a &amp;&amp; b` and `a || b` are the `if` Operators.ck writes for them;</item>
/// <item>a function's `= value`, a lambda's or an arm's body without braces, and `else if` are blocks;</item>
/// <item>a step of a pipe by its name is its call on the value coming down, a <see cref="HirPiped"/>.</item>
/// </list>
/// Every name stays as written, for the resolver to resolve. Every node's span covers its children's, and a node the
/// source does not write as it stands, a desugared loop or `if`, a yield, or a branch of an operator's `if`, has a
/// synthetic span inside what it was made from. Each visit is exhaustive over the AST's visitors, so a new construct is
/// a compile error here until it has its HIR.
/// </summary>
public sealed class HirBuilder : IExpressionVisitor<HirExpression>, IStatementVisitor, IItemVisitor
{
    private readonly OperatorTable _operators;

    private readonly ErrorSink _sink;

    /// <summary>The build, whose one slot, an expression's parentheses, the program seals once every file is built.</summary>
    private readonly HirPhase _phase;

    /// <summary>The items of the file built now, in source order.</summary>
    private readonly List<HirItem> _items = [];

    /// <summary>The name of the module of the file built now.</summary>
    private string _module = string.Empty;

    /// <summary>The actors the config lists, with the crash policy of each, once its value is read; none without one.</summary>
    private IReadOnlyList<ListedActor> _listed = [];

    /// <summary>The web actors of the project, each an actor whose verb and path the desugaring took, by name.</summary>
    private readonly HashSet<string> _routes = new(StringComparer.Ordinal);

    /// <summary>The statements of each block open now, the innermost on top, each in source order.</summary>
    private readonly Stack<List<HirStatement>> _blocks = new();

    /// <summary>The name of what an await's send answers, numbered after its await point.</summary>
    private const string AwaitAsked = "await.asked";

    /// <summary>The name of the ticket an await keeps, numbered after its await point.</summary>
    private const string AwaitTicket = "await.ticket";

    /// <summary>
    /// The actor each await of the function built now sends to, as its operand writes it, in the order of their await
    /// points; null for an await of an operand that writes none.
    /// </summary>
    private List<TypeRef?> _awaited = [];

    private HirBuilder(OperatorTable operators, ErrorSink sink, HirPhase phase)
    {
        _operators = operators;
        _sink = sink;
        _phase = phase;
    }

    /// <summary>
    /// The stdlib's program: its <paramref name="units"/>, whose operators <paramref name="operators"/> declares, built
    /// once for every project, its providers among them: the config only chooses which provider an effect uses, and the
    /// roster a provider starts is reached through `Roster&lt;Listed&gt;`, whose impl each project makes. A refusal is
    /// reported into <paramref name="sink"/>, and the build goes on without what it refused.
    /// </summary>
    public static HirProgram Stdlib(IReadOnlyList<SourceFile> units, OperatorTable operators, ErrorSink sink)
        => HirProgram.Build(phase =>
        {
            var builder = new HirBuilder(operators, sink, phase);
            IReadOnlyList<HirFile> built = [.. units.Select(unit => builder.File(unit, HirSide.Stdlib, header: false))];
            return (built, new Providers(units));
        });

    /// <summary>
    /// A project's program over <paramref name="stdlib"/>, the program of the stdlib's <paramref name="units"/>: its
    /// config file, then its <paramref name="headers"/> and <paramref name="sources"/>, whose operators
    /// <paramref name="operators"/> declares, and the providers across the stdlib's units and its own. The config file
    /// comes first, so a project type that takes the name of one of its types is the one refused. The roster of the actors the config
    /// lists is the project's, a file of the module `config` the compiler makes at the config file or, without one, at
    /// its <paramref name="manifest"/>: the stdlib is the same for every project. A refusal is reported into <paramref
    /// name="sink"/>, and the build goes on without what it refused.
    /// </summary>
    public static HirProgram Project(HirProgram stdlib, IReadOnlyList<SourceFile> units, IReadOnlyList<SourceFile> headers,
        IReadOnlyList<SourceFile> sources, SourceFile manifest, OperatorTable operators, ConfigFile? config, ErrorSink sink)
        => HirProgram.Extend(stdlib, phase =>
        {
            var builder = new HirBuilder(operators, sink, phase);
            List<SourceFile> project = [.. headers, .. sources];
            var providers = new Providers([.. units, .. project]);
            var desugaring = new ConfigDesugaring(sink, project, providers, ActorDesugaring.Mailboxes(units));
            HirConfig? value = null;
            (ConfigFile, HirConfig)? environment = null;
            if (config is not null)
            {
                value = sink.Within(config.Id, () => desugaring.Value(config, [.. config.Fields.Select(builder.Field)]));
                builder._listed = value.Actors;
                environment = (config, value);
            }

            List<HirFile> files = [];
            if (desugaring.Environment(environment) is { } written)
            {
                files.Add(written);
            }

            List<HirFile> built = [.. headers.Select(file => builder.File(file, HirSide.Project, header: true)),
                .. sources.Select(file => builder.File(file, HirSide.Project, header: false))];
            if (Rosters(units))
            {
                files.Add(ConfigDesugaring.Roster(desugaring.Started(value), builder._routes, config, manifest));
            }

            files.AddRange(built);
            return (files, providers);
        });

    private HirFile File(SourceFile file, HirSide side, bool header) =>
        _sink.Within(file.Id, () => Items(file, side, header));

    private HirFile Items(SourceFile file, HirSide side, bool header)
    {
        _items.Clear();
        _module = file.Module.Name.Text;
        foreach (var item in file.Items)
        {
            item.Accept(this);
        }

        var module = file.Module;
        return new HirFile(Spans.Of(file), side, header, new HirModule(Spans.Of(module), module.Name, [.. module.Effects.Select(effect => effect.Name)]), [.. _items]);
    }

    /// <summary>Whether the stdlib's `mod Actors` declares `newtype Listed`, the type every project implements its roster at.</summary>
    private static bool Rosters(IReadOnlyList<SourceFile> stdlib)
    {
        var actors = stdlib.FirstOrDefault(unit => unit.Module.Name.Is(ActorDesugaring.ActorsModule));
        if (actors is null)
        {
            return false;
        }

        return actors.Items.OfType<DistinctDecl>().Any(distinct => distinct.Name.Is(ActorDesugaring.ListedType));
    }

    void IItemVisitor.VisitFn(FnDecl fn) => _items.Add(Fn(fn));

    void IItemVisitor.VisitConst(ConstDecl constant) =>
        _items.Add(new HirConst(Spans.Of(constant), constant.Name, HirTypes.Type(constant.Type), Expression(constant.Value)));

    void IItemVisitor.VisitRecord(RecordDecl record) => _items.Add(Record(record));

    void IItemVisitor.VisitData(DataDecl data) =>
        _items.Add(new HirData(Spans.Of(data), HirTypes.Head(data, data.Name, data.Generics, TypeParameter), [.. data.Variants.Select(Variant)]));

    void IItemVisitor.VisitEffect(EffectDecl effect) =>
        _items.Add(new HirEffect(Spans.Of(effect), effect.Name, [.. effect.Operations.Select(Fn)]));

    void IItemVisitor.VisitTrait(TraitDecl trait) => _items.Add(new HirTrait(
        Spans.Of(trait),
        HirTypes.Head(trait, trait.Name, trait.Generics, TypeParameter),
        trait.Composes is { } composes ? HirTypes.Composes(composes) : null,
        HirTypes.Where(trait.Where),
        [.. trait.Fields.Select(TypeParameter)],
        [.. trait.Methods.Select(Fn)]));

    void IItemVisitor.VisitImpl(ImplDecl impl) => _items.Add(new HirImpl(
        Spans.Of(impl), HirTypes.Type(impl.Trait), HirTypes.Where(impl.Where),
        [.. impl.Fields.Select(HirTypes.Part)], [.. impl.Methods.Select(Fn)]));

    /// <summary>
    /// A mock: its state, each field a `let` as a function's body writes one, which is one object of the record
    /// `StdioConsole::mock` of its module, as an actor's state is; then each of its functions. A module holds one mock,
    /// whose record its name names, so a second is refused and left out.
    /// </summary>
    void IItemVisitor.VisitMock(MockBlock mock)
    {
        if (_items.OfType<HirMock>().Any())
        {
            _sink.Report(mock.Id, $"`{_module}` holds a second mock", "Keep one `mock { … }` per module, with every field and function in it.",
                ErrorCodes.Duplicate);
            return;
        }

        var make = new Synthesis(mock.File, mock.Span);
        var state = make.State(make.Span, make.Word($"{_module}::{mock.Keyword.Text}"), [.. mock.Fields.Select(StateField)]);
        _items.Add(state.Record);
        _items.Add(new HirMock(Spans.Of(mock), state, [.. mock.Functions.Select(Fn)]));
    }

    /// <summary>A field of a state, an actor's or a mock's, as its `let` writes it.</summary>
    private HirStateField StateField(LetStatement field) =>
        new(Spans.Of(field), field.Mut, field.Name, HirTypes.Required(field), Expression(field.Value));

    /// <summary>An actor: its type, its state and the impls it desugars into, as <see cref="ActorDesugaring"/> says.</summary>
    void IItemVisitor.VisitActor(ActorDecl actor)
    {
        var (items, routes) = new ActorDesugaring(_sink, Awaiting, StateField).Items(actor, Listed(actor));
        _items.AddRange(items);
        if (routes)
        {
            _routes.Add(actor.Name.Text);
        }
    }

    /// <summary>
    /// The crash policy and the mailbox the config writes for <paramref name="actor"/>; the defaults for an actor the
    /// config does not list, which is refused.
    /// </summary>
    private ListedActor Listed(ActorDecl actor)
    {
        var listed = _listed.FirstOrDefault(each => each.Name == actor.Name.Text);
        if (listed is null)
        {
            return ListedActor.Unlisted(actor.Name.Text);
        }

        return listed;
    }

    /// <summary>The function <paramref name="fn"/> declares, and the actor each of its awaits sends to, in the order of their await points.</summary>
    private (HirFn Fn, IReadOnlyList<TypeRef?> Awaited) Awaiting(FnDecl fn)
    {
        var built = Fn(fn);
        return (built, _awaited);
    }

    void IItemVisitor.VisitLeaf(LeafDecl leaf) => _items.Add(new HirLeaf(Spans.Of(leaf), leaf.Name, [.. leaf.Attributes.Attributes.SelectMany(attribute =>
        Literal(leaf, attribute) is { } literal ? [new HirLeafAttribute(Spans.Of(attribute), attribute.Name, literal)] : Array.Empty<HirLeafAttribute>())]));

    /// <summary>
    /// The one token of a leaf's attribute, a literal: an integer, `true` or `false`. Any other value is refused, and
    /// the leaf is built without the attribute.
    /// </summary>
    private Token? Literal(LeafDecl leaf, NamedValue attribute) => attribute.Value switch
    {
        IntegerExpression { Sign: null } integer => integer.Literal,
        BoolExpression literal => literal.Word,
        _ => NoLiteral(leaf, attribute),
    };

    private Token? NoLiteral(LeafDecl leaf, NamedValue attribute)
    {
        _sink.Report(((Node?)attribute.Value ?? attribute.Type!).Id, $"the leaf `{leaf.Name.Text}` sets `{attribute.Name.Text}` to other than a literal",
            "A leaf's attribute is an integer, `true` or `false`, as in `size: 8, signed: true`.", ErrorCodes.LeafAttribute);
        return null;
    }

    void IItemVisitor.VisitAlias(AliasDecl alias) =>
        _items.Add(new HirAlias(Spans.Of(alias), HirTypes.Head(alias, alias.Name, alias.Generics, TypeParameter), HirTypes.Type(alias.Target)));

    void IItemVisitor.VisitDistinct(DistinctDecl distinct)
    {
        var head = HirTypes.Head(distinct, distinct.Name, distinct.Generics, TypeParameter);
        var representation = HirTypes.Type(distinct.Representation);
        _items.Add(new HirDistinct(Spans.Of(distinct), head, representation, HirTypes.Derive(distinct.Derive)) { Terminated = Terminated(distinct) });
    }

    void IItemVisitor.VisitNewtype(NewtypeDecl newtype) =>
        _items.Add(new HirNewtype(Spans.Of(newtype), HirTypes.Head(newtype, newtype.Name, newtype.Generics, TypeParameter)));

    /// <summary>An operator declaration, whose signature writes its parameters and its result alone.</summary>
    void IItemVisitor.VisitOperator(OperatorDecl declaration) => _items.Add(new HirOperatorDecl(
        Spans.Of(declaration),
        declaration.Fixity,
        declaration.GlyphTokens,
        Attributes(declaration.Attributes),
        new HirSignature(
            Spans.Written(declaration.File, TextSpan.Cover(declaration.Parameters.Span, declaration.Returns.Span)),
            generics: null,
            parameters: HirTypes.List(declaration.Parameters, ValueParameter),
            where: null,
            row: null,
            returns: HirTypes.Type(declaration.Returns)),
        Body(declaration.Body)));

    /// <summary>A function, whose signature spans from its generics or its parameters to its result.</summary>
    private HirFn Fn(FnDecl fn)
    {
        _awaited = [];
        var signature = fn.Signature;
        var first = signature.Generics?.Span ?? signature.Parameters.Span;
        return new HirFn(
            Spans.Of(fn),
            fn.Test is not null,
            signature.Name,
            signature.Rec is { } rec ? Expression(rec.Bound) : null,
            new HirSignature(
                Spans.Written(fn.File, TextSpan.Cover(first, signature.Returns.Span)),
                generics: HirTypes.Optional(signature.Generics, TypeParameter),
                parameters: HirTypes.List(signature.Parameters, ValueParameter),
                where: HirTypes.Where(signature.Where),
                row: signature.Row is { } row ? new HirEffectRow(Spans.Of(row), [.. row.Effects.Select(EffectName)]) : null,
                returns: HirTypes.Type(signature.Returns)),
            fn.Body is { } body ? Body(body) : null) { Answers = signature.Answers?.Effect, Syscall = Syscall(fn) };
    }

    /// <summary>
    /// The literal of the syscall <paramref name="fn"/>, a Floor leaf of the kernel, makes, `{ syscall: N }` after its
    /// name, or null when it writes no attributes. Only a function of Floor without a body writes them, and its one
    /// attribute is the syscall's number, an integer literal; any other is refused, and the function is built
    /// without it.
    /// </summary>
    private Token? Syscall(FnDecl fn)
    {
        if (fn.Signature.Attributes is not { } attributes)
        {
            return null;
        }

        var name = fn.Name.Text;
        if (fn.Body is not null)
        {
            _sink.Report(attributes.Id, $"the function `{name}` has a body and writes attributes, which only a Floor leaf of the kernel writes",
                "A Floor leaf of the kernel is a function without a body, as `fn leaf { syscall: N } (…) -> …`.", ErrorCodes.AttributesOfNoKernelItem);
            return null;
        }

        if (KernelAttribute(attributes, name, Syntax.Syscall) is not { } attribute)
        {
            return null;
        }

        if (attribute.Value is IntegerExpression { Sign: null } integer)
        {
            return integer.Literal;
        }

        _sink.Report(((Node?)attribute.Value ?? attribute.Type!).Id, $"the leaf `{name}` sets `{Syntax.Syscall}` to other than the integer literal of a syscall's number",
            "A leaf of the kernel writes the number of its syscall as an integer literal, the number Linux on x86-64 gives it.", ErrorCodes.KernelAttribute);
        return null;
    }

    /// <summary>
    /// Whether <paramref name="distinct"/> is a distinct type of the kernel, `{ terminated: true }` after its name.
    /// Only a distinct type of Floor writes attributes, and its one attribute is `terminated: true`; any other is
    /// refused, and the type is built as any distinct type.
    /// </summary>
    private bool Terminated(DistinctDecl distinct)
    {
        if (distinct.Attributes is not { } attributes)
        {
            return false;
        }

        var name = distinct.Name.Text;
        if (KernelAttribute(attributes, name, Syntax.Terminated) is not { } attribute)
        {
            return false;
        }

        if (attribute.Value is BoolExpression { Word: var word } && word.Is(Syntax.True))
        {
            return true;
        }

        _sink.Report(((Node?)attribute.Value ?? attribute.Type!).Id, $"the type `{name}` sets `{Syntax.Terminated}` to other than `true`",
            "A distinct type of the kernel ended by a 0 byte writes `terminated: true`.", ErrorCodes.KernelAttribute);
        return false;
    }

    /// <summary>
    /// The one attribute <paramref name="attributes"/> of the item of the kernel <paramref name="name"/> writes, named
    /// <paramref name="expected"/>, or null, the item refused, when it lies outside Floor or writes any other.
    /// </summary>
    private NamedValue? KernelAttribute(AttributeBlock attributes, string name, string expected)
    {
        if (_module != Syntax.FloorModule)
        {
            _sink.Report(attributes.Id, $"`{name}` of `{_module}` writes attributes, which only an item of the kernel in Floor writes",
                "Only Floor.ckh declares the items of the kernel; a declaration of any other module writes no attributes.", ErrorCodes.AttributesOfNoKernelItem);
            return null;
        }

        if (attributes.Attributes is [var attribute] && attribute.Name.Is(expected))
        {
            return attribute;
        }

        _sink.Report(attributes.Id, $"`{name}` writes attributes other than the one `{expected}` of an item of the kernel",
            $"An item of the kernel writes `{expected}` alone.", ErrorCodes.KernelAttribute);
        return null;
    }

    /// <summary>An effect a row names, a name or a path of names alone.</summary>
    private static HirEffectName EffectName(RowEntry entry) =>
        new(Spans.Of(entry), [.. entry.Segments.Select(segment => new HirEffectSegment(Spans.Of(segment), segment.Name))]);

    private static HirTypeParameter TypeParameter(Parameter parameter) =>
        new(Spans.Of(parameter), parameter.Name, HirTypes.Written(parameter), HirTypes.Default(parameter));

    private static HirVariantParameter VariantParameter(Parameter parameter) => new(Spans.Of(parameter), parameter.Name, HirTypes.Written(parameter));

    private static HirFieldDecl FieldDecl(Parameter field) => new(Spans.Of(field), field.Name, HirTypes.Required(field));

    private static HirValueParameter ValueParameter(Parameter parameter) => new(Spans.Of(parameter), parameter.Mut, parameter.Name, HirTypes.Required(parameter));

    private static HirLambdaParameter LambdaParameter(Parameter parameter) => new(Spans.Of(parameter), parameter.Name, HirTypes.Written(parameter));

    /// <summary>A record, with the type parameters it declares, and its fields, one or more, or none when it writes no braces.</summary>
    private static HirRecordDecl Record(RecordDecl record) => new(Spans.Of(record), HirTypes.Head(record, record.Name, record.Generics, TypeParameter),
        HirTypes.Optional(record.FieldList, FieldDecl));

    private static HirVariant Variant(RecordDecl variant) =>
        new(Spans.Of(variant), HirTypes.Head(variant, variant.Name, variant.Generics, VariantParameter), HirTypes.Optional(variant.FieldList, FieldDecl));

    private List<HirAttribute> Attributes(AttributeBlock attributes) => [.. attributes.Attributes.Select(Attribute)];

    /// <summary>An attribute: its value, or after `trait` the type the parser reads in its place.</summary>
    private HirAttribute Attribute(NamedValue attribute) => attribute.Value is { } value
        ? new HirValueAttribute(Spans.Of(attribute), attribute.Name, Expression(value))
        : new HirTypeAttribute(Spans.Of(attribute), attribute.Name, HirTypes.Type(attribute.Type!));

    /// <summary>A function's body: its block, or `= value` as a block of its tail alone, which spans the `=` too.</summary>
    private HirBlock Body(FnBody body) => body.Block is { } block
        ? Block(block, valueless: false)
        : new HirBlock(Spans.Of(body), [], Expression(body.Value!), close: null);

    /// <summary>
    /// A block. One that is <paramref name="valueless"/> answers no value, so an `if`, a `match` or a call at its end is a
    /// statement; any other tail stays, for the checker to refuse.
    /// </summary>
    private HirBlock Block(Block block, bool valueless)
    {
        HirExpression? tail = null;
        var statements = Statements(block.Statements, () =>
        {
            if (block.Tail is { } written && !(valueless && Ending(written)))
            {
                tail = Expression(written);
            }
        });
        return new HirBlock(Spans.Of(block), statements, tail, block.Close);
    }

    /// <summary>
    /// The statements of a block, built into a list of their own, which stays the one statements are added to while
    /// <paramref name="end"/> builds what ends the block.
    /// </summary>
    private List<HirStatement> Statements(IEnumerable<Statement> written, Action end)
    {
        _blocks.Push([]);
        foreach (var statement in written)
        {
            statement.Accept(this);
        }

        end();
        return _blocks.Pop();
    }

    private void Add(HirStatement statement) => _blocks.Peek().Add(statement);

    /// <summary>
    /// Adds <paramref name="tail"/> of a block that answers no value as the statement it is when it is an `if` or a
    /// `match`, whose branches answer no value either, or a call or a pipe, which the checker holds to Unit, and answers
    /// whether it was one.
    /// </summary>
    private bool Ending(Expression tail)
    {
        if (tail is CallExpression or PipeExpression)
        {
            Add(Statement(tail));
            return true;
        }

        if (tail is IfExpression conditional)
        {
            Add(new HirIfStatement(If(conditional, valueless: true), ends: true));
            return true;
        }

        if (tail is MatchExpression match)
        {
            Add(new HirMatchStatement(Match(match, valueless: true), ends: true));
            return true;
        }

        return false;
    }

    /// <summary>A `let`, whose binding `name: Type = value` spans from its name to its value.</summary>
    public void VisitLet(LetStatement let) => Add(new HirLet(Spans.Of(let), let.Mut, new HirBinding(
        Spans.Written(let.File, TextSpan.Cover(let.Name.Span, let.Value.Span)), let.Name, HirTypes.Written(let), Expression(let.Value))));

    /// <summary>
    /// A write, or an update of fields when it writes a field list. `target = value` is the same write, which keeps its
    /// `=` for the checker.
    /// </summary>
    public void VisitWrite(WriteStatement write)
    {
        var assigned = write.Mut is null ? write.Separator : null;
        if (write.Fields is { } update)
        {
            Add(new HirUpdate(Spans.Of(write), assigned, Expression(write.Target), [.. update.Fields.Select(Field)]));
        }
        else
        {
            Add(new HirWrite(Spans.Of(write), assigned, target: Expression(write.Target), value: Expression(write.Value!)));
        }
    }

    /// <summary>A call written as a statement, whatever its callee, or a pipe: the call or the pipe as a statement of its own.</summary>
    public void VisitCall(CallStatement call) => Add(Statement(call.Performed));

    /// <summary><paramref name="performed"/>, a call or a pipe, as a statement of its own, which the statement refuses anything else as.</summary>
    private HirCallStatement Statement(Expression performed) => new(Spans.Of(performed), Expression(performed));

    public void VisitRegion(RegionStatement region) => Add(new HirRegion(Spans.Of(region),
        region.Name is { } name ? new HirName(Spans.Written(region.File, name.Span), name) : null, Block(region.Body, valueless: true)));

    public void VisitWhile(WhileStatement loop) => Add(new HirLoop(
        Spans.Of(loop),
        new HirWhile(Spans.Written(loop.File, TextSpan.Cover(loop.Keyword.Span, loop.Condition.Span)), Expression(loop.Bound), Expression(loop.Condition)),
        Block(loop.Body, valueless: true)));

    public void VisitFor(ForStatement loop) => Add(new HirLoop(Spans.Of(loop), Over(loop.Mut, loop.Clause), Block(loop.Body, valueless: true)));

    public void VisitIf(IfStatement statement) => Add(new HirIfStatement(If(statement.If, valueless: true), ends: false));

    public void VisitMatch(MatchStatement statement) => Add(new HirMatchStatement(Match(statement.Match, valueless: true), ends: false));

    private HirOver Over(Token? mut, ForClause clause) => new(
        Spans.Of(clause),
        mut,
        value: Variable(clause.Value),
        index: clause.Index is { } index ? Variable(index) : null,
        Expression(clause.Iterable));

    private static HirLoopVariable Variable(LoopVariable variable) => new(Spans.Of(variable), variable.Name);

    private HirExpression Expression(Expression expression) => expression.Accept(this);

    /// <summary>The parentheses go: the expression inside the innermost pair is built, and holds the outermost pair.</summary>
    public HirExpression VisitParen(ParenExpression paren)
    {
        var inner = paren.Inner;
        while (inner is ParenExpression nested)
        {
            inner = nested.Inner;
        }

        var built = Expression(inner);
        built.Parens.Write(_phase, Spans.Of(paren));
        return built;
    }

    public HirExpression VisitInteger(IntegerExpression literal) => new HirInteger(Spans.Of(literal), literal.Sign, literal.Literal);

    public HirExpression VisitMarked(MarkedExpression literal) => new HirMarked(Spans.Of(literal), literal.Sign, literal.Prefix, literal.Body, literal.Suffix);

    public HirExpression VisitFraction(FractionExpression literal) => new HirFraction(Spans.Of(literal), literal.Sign, literal.Literal);

    public HirExpression VisitString(StringExpression literal) => new HirString(Spans.Of(literal), literal.Literal);

    public HirExpression VisitChar(CharExpression literal) => new HirChar(Spans.Of(literal), literal.Literal);

    public HirExpression VisitBool(BoolExpression literal) => new HirBool(Spans.Of(literal), literal.Word);

    public HirExpression VisitList(ListExpression list) => List(list);

    private HirList List(ListExpression list) => new(Spans.Of(list), [.. list.Elements.Select(element => Expression(element.Value))]);

    public HirExpression VisitRecord(RecordExpression record) => new HirRecord(
        Spans.Of(record),
        [.. record.Name.Select(HirTypes.Segment)],
        [.. record.Fields.Select(Field)]);

    private HirFieldValue Field(FieldInit field) => new(Spans.Of(field), field.Name, Expression(field.Value));

    public HirExpression VisitLambda(LambdaExpression lambda) => new HirLambda(Spans.Of(lambda), LambdaParameters(lambda), LambdaBody(lambda));

    /// <summary>The parameters of a lambda, or of a lambda step.</summary>
    private static IReadOnlyList<HirLambdaParameter> LambdaParameters(LambdaExpression lambda) => [.. lambda.Parameters.Select(LambdaParameter)];

    /// <summary>The body of a lambda, or of a lambda step, which answers a value.</summary>
    private HirBlock LambdaBody(LambdaExpression lambda) => Block(lambda.Body, valueless: false);

    /// <summary>
    /// A pipe: its first value, then each step, a lambda's parameters and body run in place, or a function by its name
    /// written as its call on the value coming down, a <see cref="HirPiped"/> whose span is the chain up to the step. A
    /// step by its name spans from the chain's start to its own end, synthetic, so it holds that value; a lambda step
    /// spans the lambda it is written as.
    /// </summary>
    public HirExpression VisitPipe(PipeExpression pipe)
    {
        var operand = Expression(pipe.Operand);
        var start = pipe.Operand.Span.Start;
        var coming = pipe.Operand.Span.End;
        var steps = new List<HirPipeStep>();
        foreach (var step in pipe.Steps)
        {
            var span = Spans.Synthetic(pipe.File, new TextSpan(start, step.Span.End));
            steps.Add(Step(step.Step, span, Spans.Synthetic(pipe.File, new TextSpan(start, coming))));
            coming = step.Span.End;
        }

        return new HirPipe(Spans.Of(pipe), operand, steps);
    }

    /// <summary>The step <paramref name="step"/> writes: a lambda step, or a call spanning <paramref name="span"/> on the value coming down, which spans <paramref name="piped"/>.</summary>
    private HirPipeStep Step(Expression step, HirSpan span, HirSpan piped)
    {
        if (step is LambdaExpression lambda)
        {
            return new HirLambdaStep(Spans.Of(lambda), LambdaParameters(lambda), LambdaBody(lambda));
        }

        return new HirNamedStep(span, new HirCall(span, Expression(step), [new HirPiped(piped)]));
    }

    public HirExpression VisitIf(IfExpression conditional) => If(conditional, valueless: false);

    /// <summary>An `if`; one whose value is unused has branches that answer none.</summary>
    private HirIf If(IfExpression conditional, bool valueless) => new(
        Spans.Of(conditional),
        conditional.IfWord,
        Expression(conditional.Condition),
        then: Block(conditional.Then, valueless),
        otherwise: conditional.Otherwise is { } otherwise ? Block(otherwise, valueless) : null);

    public HirExpression VisitMatch(MatchExpression match) => Match(match, valueless: false);

    /// <summary>A `match`; one whose value is unused has arms that answer none.</summary>
    private HirMatch Match(MatchExpression match, bool valueless) => new(
        Spans.Of(match),
        match.Mut,
        Expression(match.Subject),
        [.. match.Arms.Select(arm => new HirMatchArm(Spans.Of(arm), Pattern(arm.Pattern), HirTypes.Where(arm.Where), Block(arm.Body, valueless)))]);

    /// <summary>
    /// The one case a pattern the parser reads is: an integer or a truth, a variant or a record by its path with the
    /// patterns it holds, a binding the parser read, with its type or without, `_`, or a bare name, which names a case.
    /// </summary>
    private HirPattern Pattern(MatchPattern pattern)
    {
        var span = Spans.Of(pattern);
        if (pattern.Literal is { } literal)
        {
            return new HirLiteralPattern(span, Expression(literal));
        }

        if (pattern.Path is { } path)
        {
            return new HirVariantPattern(span, [.. path.Select(HirTypes.Segment)], PatternList(pattern.Values));
        }

        var bare = pattern.Bare!;
        var type = bare.Type is { } written ? HirTypes.Type(written) : null;
        List<HirJoinedName> joined = [.. pattern.Joined.Select(name => new HirJoinedName(Spans.Of(name), joiner: name.Joiner, name: name.Name))];
        if (bare.Discarded && type is null)
        {
            return new HirDiscardPattern(span, bare.Name, joined);
        }

        if (pattern.Binds)
        {
            return new HirBindingPattern(span, bare.Name, type);
        }

        return new HirCasePattern(span, bare.Name, joined);
    }

    /// <summary>The patterns a variant or a record pattern holds, or null where it holds none.</summary>
    private HirPatternList? PatternList(PatternList? list)
    {
        if (list is null)
        {
            return null;
        }

        var fields = new List<HirPatternField>();
        foreach (var field in list.Fields)
        {
            fields.Add(new HirPatternField(Spans.Of(field), field.Name, field.Alone, Pattern(field.Pattern)));
        }

        return new HirPatternList(Spans.Of(list), list.Open, fields);
    }

    public HirExpression VisitName(NameExpression name) => new HirName(Spans.Of(name), name.Name);

    /// <summary>
    /// An application through its operator's trait, or the `if` Operators.ck writes for an operator without one, as
    /// `a &amp;&amp; b`, with each operand where the body reads its parameter, so an operand runs only when the branch
    /// that reads it runs. Its span is the application's, and synthetic, and so is each branch's block. An operator
    /// whose body is no such `if` is an application, which the checker refuses.
    /// </summary>
    public HirExpression VisitOperator(OperatorExpression application)
    {
        var span = Spans.Of(application);
        var operands = application.Operands;
        var declaration = _operators.Declaration(application);
        if (WrittenIf(declaration) is not (var condition, var then, var otherwise))
        {
            return new HirApply(span, application.Operator, Expression(operands[0]), application.Infix ? Expression(operands[1]) : null);
        }

        return new HirIf(span with { Synthetic = true }, application.Operator, Part(application, declaration, condition),
            then: Branch(application, declaration, then), otherwise: Branch(application, declaration, otherwise), infix: declaration.Infix);
    }

    /// <summary>A branch of an operator's `if`: a block of the one part it reads, synthetic, spanning that part.</summary>
    private HirBlock Branch(OperatorExpression application, OperatorDecl declaration, Expression branch)
    {
        var value = Part(application, declaration, branch);
        return new HirBlock(value.Span with { Synthetic = true }, [], value, close: null);
    }

    /// <summary>
    /// A part of an operator's `if`: the operand where it reads a parameter, built from the program, or its `true` or
    /// `false`, built again at the application, synthetic.
    /// </summary>
    private HirExpression Part(OperatorExpression application, OperatorDecl declaration, Expression part) => part is NameExpression name
        ? Expression(application.Operands[Names(declaration).IndexOf(name.Name.Text)])
        : new HirBool(Spans.Synthetic(application.File, application.Span), ((BoolExpression)part).Word);

    /// <summary>
    /// The condition and the two branch values of the `if` the body of <paramref name="declaration"/> is written out
    /// as, as `if a { b } else { false }`, when it has no trait, and its condition and its two branches each are a
    /// parameter or `true` or `false` and it reads each parameter once; else null. Nothing else of Operators.ck is
    /// built, so no span of Operators.ck lies in a program's HIR.
    /// </summary>
    private static (Expression Condition, Expression Then, Expression Otherwise)? WrittenIf(OperatorDecl declaration)
    {
        if (declaration.Trait is not null
            || declaration.Body is not { Statements.Count: 0, Tail: IfExpression written }
            || written is not { Then: { Statements.Count: 0, Tail: { } then }, Otherwise: { Statements.Count: 0, Tail: { } otherwise } })
        {
            return null;
        }

        Expression[] parts = [written.Condition, then, otherwise];
        var read = parts.OfType<NameExpression>().Select(name => name.Name.Text);
        return parts.All(part => part is BoolExpression or NameExpression) && read.Order().SequenceEqual(Names(declaration).Order())
            ? (written.Condition, then, otherwise)
            : null;
    }

    private static List<string> Names(OperatorDecl declaration) => [.. declaration.Parameters.Parameters.Select(parameter => parameter.Name.Text)];

    public HirExpression VisitIs(IsExpression test) =>
        new HirTypeTest(Spans.Of(test), Expression(test.Subject), test.Negated, Pattern(test.Pattern));

    public HirExpression VisitCoercion(CoercionExpression coercion) =>
        new HirCoercion(Spans.Of(coercion), Expression(coercion.Value), HirTypes.Type(coercion.Target));

    public HirExpression VisitPath(PathExpression path) => new HirPath(Spans.Of(path), [.. path.Segments.Select(HirTypes.Segment)]);

    public HirExpression VisitCall(CallExpression call) => Call(call);

    private HirCall Call(CallExpression call) =>
        new(Spans.Of(call), Expression(call.Callee), [.. call.Arguments.Select(argument => Expression(argument.Value))]);

    /// <summary>
    /// `await Supervisor::send&lt;A&gt;(m)`: the operand bound as what the send answers at the call's next await point,
    /// the ticket it holds when the Supervisor delivered the message, and the answer taken over that ticket, as
    /// <see cref="HirAwait"/> says. Whether the operand is a send the checker holds, once its name is resolved.
    /// </summary>
    public HirExpression VisitAwait(AwaitExpression awaited)
    {
        var make = new Synthesis(awaited.File, awaited.Span);
        _awaited.Add(Actor(awaited.Operand));
        var point = _awaited.Count;
        var maybeTicket = make.Type(LanguageNames.Option, [make.Type(ActorDesugaring.TicketRecord)]);
        var asked = make.Let($"{AwaitAsked}{point}", maybeTicket, Expression(awaited.Operand));
        var ticket = $"{AwaitTicket}{point}";
        var delivered = new HirBindingPattern(make.Span, make.Word(ticket), make.Type(ActorDesugaring.TicketRecord));
        var answer = make.Call(make.Segment(ActorDesugaring.SupervisorEffect), make.Segment(ActorDesugaring.TakeAnswerOperation), [make.Name(ticket)]);
        return new HirAwait(Spans.Of(awaited), asked, delivered, answer, point);
    }

    /// <summary>
    /// The actor <paramref name="operand"/> sends to when it is written as a send, `Supervisor::send&lt;A&gt;(m)`: A,
    /// the first type it writes after the operation's name. Null for an operand written otherwise, which the checker
    /// refuses as no send.
    /// </summary>
    private static TypeRef? Actor(Expression operand)
    {
        if (operand is not CallExpression { Callee: PathExpression { Segments: [_, var operation] } })
        {
            return null;
        }

        if (operation.Arguments?.Arguments is not [{ Type: { } actor }, ..])
        {
            return null;
        }

        return actor;
    }

    public HirExpression VisitField(FieldExpression field) => new HirField(Spans.Of(field), Expression(field.Target), field.Name, HirTypes.Arguments(field.Arguments));

    public HirExpression VisitMockMember(MockMember read) => new HirMockMember(Spans.Of(read), read.Module, read.Member);

    public HirExpression VisitIndex(IndexExpression index) =>
        new HirIndex(Spans.Of(index), target: Expression(index.Target), index: Expression(index.Index));

    /// <summary>
    /// `[for n in l if c => v]` is the list its loop writes: each iteration runs `if c { body; yield v; }`, and
    /// without a filter the body and its yield alone. The collect holds that `if` as its filter. The loop spans from its
    /// clause to the body, and the filter's `if` from its `if` to the body, each synthetically.
    /// </summary>
    public HirExpression VisitComprehension(ComprehensionExpression comprehension)
    {
        var body = comprehension.Body;
        var loop = Spans.Synthetic(comprehension.File, TextSpan.Cover(comprehension.Clause.Span, body.Span));
        var head = Over(null, comprehension.Clause);
        if (comprehension.Filter is not { } filter)
        {
            return new HirCollect(Spans.Of(comprehension), new HirLoop(loop, head, Yielding(body)));
        }

        var span = Spans.Synthetic(body.File, TextSpan.Cover(filter.IfWord.Span, body.Span));
        return new HirCollect(Spans.Of(comprehension), loop, head,
            new HirIf(span, filter.IfWord, Expression(filter.Condition), then: Yielding(body), otherwise: null));
    }

    /// <summary>A comprehension's body, its statements and then the yield of its value, which answers none itself.</summary>
    private HirBlock Yielding(Block body)
    {
        var at = body.Tail is { } tail ? tail.Span : body.Close?.Span ?? body.Span;
        var statements = Statements(body.Statements, () =>
            Add(new HirYield(Spans.Synthetic(body.File, at), body.Tail is { } value ? Expression(value) : null)));
        return new HirBlock(Spans.Of(body), statements, tail: null, body.Close);
    }
}
