using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// Builds the HIR of parsed files in one visit over the AST, removing every piece of syntactic sugar, so the checker
/// reads one small language:
/// <list type="bullet">
/// <item>parentheses go, and the expression inside is <see cref="HirExpression.Grouped"/>, spanning them;</item>
/// <item>`for` and `while` are each a <see cref="HirLoop"/>, and a comprehension is a <see cref="HirCollect"/> whose
/// loop runs its filter as an `if` statement around a <see cref="HirYield"/> of its body's value, and without a filter
/// no `if` at all;</item>
/// <item>`xs with mut xs ++ [a]` is a <see cref="HirAppend"/>;</item>
/// <item>an `if` or a `match` at the end of a block that answers no value, a loop body or a branch or arm of an `if`
/// or `match` statement, is a statement;</item>
/// <item>`a &amp;&amp; b` and `a || b` are the `if` Operators.ck writes for them;</item>
/// <item>a function's `= value`, a lambda's or an arm's body without braces, and `else if` are blocks.</item>
/// </list>
/// Every name stays as written: no pass has resolved one yet. Each visit is exhaustive over the AST's visitors, so a
/// new construct is a compile error here until it has its HIR.
/// </summary>
public sealed class HirBuilder : IExpressionVisitor<HirExpression>, IStatementVisitor, IItemVisitor
{
    /// <summary>The stdlib trait of `++`, which marks the one spelling of an append.</summary>
    private const string ConcatTrait = "Concat";

    private readonly OperatorTable _operators;

    /// <summary>The items of the file built now, in source order.</summary>
    private readonly List<HirItem> _items = [];

    /// <summary>The statements of each block open now, the innermost on top, each in source order.</summary>
    private readonly Stack<List<HirStatement>> _blocks = new();

    /// <summary>The span of the parentheses around the expression built next, outermost first, or null.</summary>
    private HirSpan? _grouped;

    private HirBuilder(OperatorTable operators) => _operators = operators;

    /// <summary>
    /// The HIR of one compile: the <paramref name="stdlib"/> units and a project's <paramref name="files"/>, whose
    /// operators <paramref name="operators"/> declares, with the project's config file.
    /// </summary>
    public static HirProgram Build(IEnumerable<SourceFile> stdlib, IEnumerable<SourceFile> files, OperatorTable operators, ConfigFile? config)
    {
        var builder = new HirBuilder(operators);
        return new HirProgram
        {
            Stdlib = [.. stdlib.Select(builder.File)],
            Files = [.. files.Select(builder.File)],
            Config = config is null ? null : Config(config),
        };
    }

    private HirFile File(SourceFile file)
    {
        _items.Clear();
        foreach (var item in file.Items)
        {
            item.Accept(this);
        }

        var module = file.Module;
        return new HirFile
        {
            Span = Spans.Of(file),
            Module = new HirModule { Span = Spans.Of(module), Name = module.Name, Effect = module.Effect },
            Items = [.. _items],
        };
    }

    private static HirConfig Config(ConfigFile config) => new()
    {
        Span = Spans.Of(config),
        Bindings = [.. config.Bindings.Select(binding =>
            new HirConfigBinding { Span = Spans.Of(binding), Effect = binding.Effect, Provider = binding.Provider })],
    };

    void IItemVisitor.VisitFn(FnDecl fn) => _items.Add(Fn(fn));

    void IItemVisitor.VisitConst(ConstDecl constant) => _items.Add(new HirConst
    {
        Span = Spans.Of(constant),
        Keyword = constant.Keyword,
        Name = constant.Name,
        Type = HirTypes.Type(constant.Type),
        Value = Expression(constant.Value),
    });

    void IItemVisitor.VisitRecord(RecordDecl record) => _items.Add(Record(record));

    void IItemVisitor.VisitData(DataDecl data) => _items.Add(new HirData
    {
        Span = Spans.Of(data),
        Keyword = data.Keyword,
        Name = data.Name,
        Generics = HirTypes.Optional(data.Generics),
        Variants = [.. data.Variants.Select(Record)],
    });

    void IItemVisitor.VisitEffect(EffectDecl effect) => _items.Add(new HirEffect
    {
        Span = Spans.Of(effect),
        Keyword = effect.Keyword,
        Name = effect.Name,
        Operations = [.. effect.Operations.Select(Fn)],
    });

    void IItemVisitor.VisitTrait(TraitDecl trait) => _items.Add(new HirTrait
    {
        Span = Spans.Of(trait),
        Keyword = trait.Keyword,
        Name = trait.Name,
        Generics = HirTypes.Optional(trait.Generics),
        Composes = HirTypes.Composes(trait.Composes),
        Methods = [.. trait.Methods.Select(Fn)],
    });

    void IItemVisitor.VisitImpl(ImplDecl impl) => _items.Add(new HirImpl
    {
        Span = Spans.Of(impl),
        Keyword = impl.Keyword,
        Generics = HirTypes.Optional(impl.Generics),
        Trait = HirTypes.Type(impl.Trait),
        Where = HirTypes.Where(impl.Where),
        Methods = [.. impl.Methods.Select(Fn)],
    });

    void IItemVisitor.VisitLeaf(LeafDecl leaf) => _items.Add(new HirLeaf
    {
        Span = Spans.Of(leaf),
        Keyword = leaf.Keyword,
        Name = leaf.Name,
        Attributes = Attributes(leaf.Attributes),
    });

    void IItemVisitor.VisitAlias(AliasDecl alias) => _items.Add(new HirAlias
    {
        Span = Spans.Of(alias),
        Keyword = alias.Keyword,
        Name = alias.Name,
        Target = HirTypes.Type(alias.Target),
    });

    void IItemVisitor.VisitNewtype(NewtypeDecl newtype) => _items.Add(new HirNewtype
    {
        Span = Spans.Of(newtype),
        Keyword = newtype.Keyword,
        Name = newtype.Name,
        Generics = HirTypes.Optional(newtype.Generics),
        Composes = HirTypes.Composes(newtype.Composes)!,
    });

    void IItemVisitor.VisitOperator(OperatorDecl declaration) => _items.Add(new HirOperatorDecl
    {
        Span = Spans.Of(declaration),
        Keyword = declaration.Keyword,
        Fixity = declaration.Fixity,
        Glyph = declaration.GlyphTokens,
        Attributes = Attributes(declaration.Attributes),
        Parameters = HirTypes.List(declaration.Parameters),
        Returns = HirTypes.Type(declaration.Returns),
        Body = Body(declaration.Body),
    });

    private HirFn Fn(FnDecl fn)
    {
        var signature = fn.Signature;
        return new HirFn
        {
            Span = Spans.Of(fn),
            Keyword = signature.Fn,
            Name = signature.Name,
            Generics = HirTypes.Optional(signature.Generics),
            Parameters = HirTypes.List(signature.Parameters),
            Where = HirTypes.Where(signature.Where),
            Row = signature.Row is { } row
                ? new HirEffectRow { Span = Spans.Of(row), Keyword = row.Keyword, Effects = [.. row.Effects.Select(entry => Expression(entry.Effect))] }
                : null,
            Returns = HirTypes.Type(signature.Returns),
            Body = fn.Body is { } body ? Body(body) : null,
        };
    }

    private HirRecordDecl Record(RecordDecl record) => new()
    {
        Span = Spans.Of(record),
        Keyword = record.Keyword,
        Name = record.Name,
        Generics = HirTypes.Optional(record.Generics),
        Fields = HirTypes.Optional(record.FieldList),
    };

    private List<HirAttribute> Attributes(AttributeBlock attributes) => [.. attributes.Attributes.Select(attribute => new HirAttribute
    {
        Span = Spans.Of(attribute),
        Name = attribute.Name,
        Value = attribute.Value is { } value ? Expression(value) : null,
        Type = attribute.Type is { } type ? HirTypes.Type(type) : null,
    })];

    /// <summary>A function's body: its block, or `= value` as a block of its tail alone, which spans the `=` too.</summary>
    private HirBlock Body(FnBody body) => body.Block is { } block
        ? Block(block, valueless: false)
        : new HirBlock { Span = Spans.Of(body), Statements = [], Tail = Expression(body.Value!) };

    /// <summary>
    /// A block. One that is <paramref name="valueless"/> answers no value, so an `if` or a `match` at its end is a
    /// statement; any other tail stays, for the checker to refuse.
    /// </summary>
    private HirBlock Block(Block block, bool valueless)
    {
        HirExpression? tail = null;
        var statements = Statements(block.Statements, () =>
        {
            if (block.Tail is { } written && !(valueless && Branching(written)))
            {
                tail = Expression(written);
            }
        });
        return new HirBlock { Span = Spans.Of(block), Statements = statements, Tail = tail, Close = block.Close };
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
    /// `match`, whose branches answer no value either, and answers whether it was one.
    /// </summary>
    private bool Branching(Expression tail)
    {
        if (tail is IfExpression conditional)
        {
            Add(new HirIfStatement { Span = Spans.Of(conditional), If = If(conditional, valueless: true) });
            return true;
        }

        if (tail is MatchExpression match)
        {
            Add(new HirMatchStatement { Span = Spans.Of(match), Match = Match(match, valueless: true) });
            return true;
        }

        return false;
    }

    public void VisitLet(LetStatement let) => Add(new HirLet
    {
        Span = Spans.Of(let),
        Mut = let.Mut,
        Name = let.Name,
        Type = HirTypes.Type(let.Type),
        Value = Expression(let.Value),
    });

    /// <summary>A write, or an append when it is written `xs with mut xs ++ [a, b]` with the `++` of the stdlib's `Concat`.</summary>
    public void VisitWithMut(WithMutStatement write)
    {
        if (write.Value is BinaryExpression { Right: ListExpression added } concat && _operators.Declaration(concat).Trait?.Text == ConcatTrait)
        {
            Add(new HirAppend
            {
                Span = Spans.Of(write),
                Target = Expression(write.Target),
                Extended = Expression(concat.Left),
                Operator = concat.Operator,
                Added = List(added),
            });
            return;
        }

        Add(new HirWrite { Span = Spans.Of(write), Target = Expression(write.Target), Value = Expression(write.Value) });
    }

    public void VisitWhile(WhileStatement loop) => Add(new HirLoop
    {
        Span = Spans.Of(loop),
        Head = new HirWhile
        {
            Span = new(loop.File, TextSpan.Cover(loop.Keyword.Span, loop.Condition.Span), Synthetic: false),
            Bound = loop.Bound,
            Condition = Expression(loop.Condition),
        },
        Body = Block(loop.Body, valueless: true),
    });

    public void VisitFor(ForStatement loop) =>
        Add(new HirLoop { Span = Spans.Of(loop), Head = Over(loop.Clause), Body = Block(loop.Body, valueless: true) });

    public void VisitIf(IfStatement statement) =>
        Add(new HirIfStatement { Span = Spans.Of(statement), If = If(statement.If, valueless: true) });

    public void VisitMatch(MatchStatement statement) =>
        Add(new HirMatchStatement { Span = Spans.Of(statement), Match = Match(statement.Match, valueless: true) });

    private HirOver Over(ForClause clause) => new()
    {
        Span = Spans.Of(clause),
        Value = Variable(clause.Value),
        Index = clause.Index is { } index ? Variable(index) : null,
        Iterable = Expression(clause.Iterable),
    };

    private static HirLoopVariable Variable(LoopVariable variable) => new() { Span = Spans.Of(variable), Name = variable.Name };

    private HirExpression Expression(Expression expression) => expression.Accept(this);

    /// <summary>
    /// The span of <paramref name="expression"/> as written: the parentheses around it when it is grouped, which it
    /// takes, so every expression takes its own before it builds any part.
    /// </summary>
    private HirSpan Written(Expression expression, out bool grouped)
    {
        grouped = _grouped is not null;
        var span = _grouped ?? Spans.Of(expression);
        _grouped = null;
        return span;
    }

    /// <summary>The parentheses go; the expression inside takes the span of the outermost pair.</summary>
    public HirExpression VisitParen(ParenExpression paren)
    {
        _grouped ??= Spans.Of(paren);
        return Expression(paren.Inner);
    }

    public HirExpression VisitInteger(IntegerExpression literal) => Integer(literal);

    private HirInteger Integer(IntegerExpression literal) =>
        new() { Span = Written(literal, out var grouped), Grouped = grouped, Sign = literal.Sign, Literal = literal.Literal };

    public HirExpression VisitString(StringExpression literal) =>
        new HirString { Span = Written(literal, out var grouped), Grouped = grouped, Literal = literal.Literal };

    /// <summary>`true` or `false`. The tokenless true of a comprehension without a filter never gets here: that comprehension has no `if`.</summary>
    public HirExpression VisitBool(BoolExpression literal) => new HirBool
    {
        Span = Written(literal, out var grouped),
        Grouped = grouped,
        Word = literal.Word ?? throw new InvalidOperationException("the tokenless true of a comprehension's missing filter reached the HIR"),
        Value = literal.Value,
    };

    public HirExpression VisitList(ListExpression list) => List(list);

    private HirList List(ListExpression list) =>
        new() { Span = Written(list, out var grouped), Grouped = grouped, Elements = [.. list.Elements.Select(element => Expression(element.Value))] };

    public HirExpression VisitRecord(RecordExpression record) => new HirRecord
    {
        Span = Written(record, out var grouped),
        Grouped = grouped,
        Name = [.. record.Name.Select(HirTypes.Segment)],
        Fields = [.. record.Fields.Select(field => new HirFieldValue { Span = Spans.Of(field), Name = field.Name, Value = Expression(field.Value) })],
    };

    public HirExpression VisitLambda(LambdaExpression lambda) => new HirLambda
    {
        Span = Written(lambda, out var grouped),
        Grouped = grouped,
        Parameters = [.. lambda.Parameters.Select(HirTypes.Parameter)],
        Body = Block(lambda.Body, valueless: false),
    };

    public HirExpression VisitIf(IfExpression conditional) => If(conditional, valueless: false);

    /// <summary>An `if`; one whose value is unused has branches that answer none.</summary>
    private HirIf If(IfExpression conditional, bool valueless)
    {
        var choice = conditional.Choice;
        return new HirIf
        {
            Span = Written(conditional, out var grouped),
            Grouped = grouped,
            Condition = Expression(choice.Condition),
            Then = Block(choice.Then, valueless),
            Otherwise = choice.Otherwise is { } otherwise ? Block(otherwise, valueless) : null,
            IfWord = conditional.IfWord,
        };
    }

    public HirExpression VisitMatch(MatchExpression match) => Match(match, valueless: false);

    /// <summary>A `match`; one whose value is unused has arms that answer none.</summary>
    private HirMatch Match(MatchExpression match, bool valueless) => new()
    {
        Span = Written(match, out var grouped),
        Grouped = grouped,
        Subject = Expression(match.Subject),
        Arms = [.. match.Arms.Select(arm => new HirMatchArm
        {
            Span = Spans.Of(arm),
            Pattern = Pattern(arm.Pattern),
            Where = HirTypes.Where(arm.Where),
            Body = Block(arm.Body, valueless),
        })],
    };

    private HirPattern Pattern(MatchPattern pattern) => new()
    {
        Span = Spans.Of(pattern),
        Literal = pattern.Literal is { } literal ? Integer(literal) : null,
        Path = pattern.Path?.Select(HirTypes.Segment).ToList(),
        Values = HirTypes.Optional(pattern.Values),
        Bare = pattern.Bare is { } bare ? HirTypes.Parameter(bare) : null,
        Joined = [.. pattern.Joined.Select(joined => new HirJoinedName { Span = Spans.Of(joined), Joiner = joined.Joiner, Name = joined.Name })],
    };

    public HirExpression VisitName(NameExpression name) =>
        new HirName { Span = Written(name, out var grouped), Grouped = grouped, Name = name.Name };

    /// <summary>
    /// An application through its operator's trait, or the `if` Operators.ck writes for an operator without one, as
    /// `a &amp;&amp; b`, whose branches read the operands: its span is the application's, and synthetic.
    /// </summary>
    public HirExpression VisitOperator(OperatorExpression application)
    {
        if (application.Written is not { } choice)
        {
            return new HirApply
            {
                Span = Written(application, out var applied),
                Grouped = applied,
                Operator = application.Operator,
                Infix = application.Infix,
                Operands = [.. application.Operands.Select(Expression)],
            };
        }

        return new HirIf
        {
            Span = Written(application, out var grouped) with { Synthetic = true },
            Grouped = grouped,
            Condition = Expression(choice.Condition),
            Then = Block(choice.Then, valueless: false),
            Otherwise = Block(choice.Otherwise!, valueless: false),
            Operator = application.Operator,
        };
    }

    public HirExpression VisitIs(IsExpression test) => new HirTypeTest
    {
        Span = Written(test, out var grouped),
        Grouped = grouped,
        Subject = Expression(test.Subject),
        Negated = test.Negated,
        Pattern = Pattern(test.Pattern),
    };

    public HirExpression VisitCoercion(CoercionExpression coercion) => new HirCoercion
    {
        Span = Written(coercion, out var grouped),
        Grouped = grouped,
        Value = Expression(coercion.Value),
        Target = HirTypes.Type(coercion.Target),
    };

    public HirExpression VisitPath(PathExpression path) =>
        new HirPath { Span = Written(path, out var grouped), Grouped = grouped, Segments = [.. path.Segments.Select(HirTypes.Segment)] };

    public HirExpression VisitCall(CallExpression call) => new HirCall
    {
        Span = Written(call, out var grouped),
        Grouped = grouped,
        Callee = Expression(call.Callee),
        Arguments = [.. call.Arguments.Select(argument => Expression(argument.Value))],
    };

    public HirExpression VisitField(FieldExpression field) =>
        new HirField { Span = Written(field, out var grouped), Grouped = grouped, Target = Expression(field.Target), Name = field.Name };

    public HirExpression VisitIndex(IndexExpression index) => new HirIndex
    {
        Span = Written(index, out var grouped),
        Grouped = grouped,
        Target = Expression(index.Target),
        Index = Expression(index.Index),
    };

    /// <summary>
    /// `[for n in l if c => v]` is the list its loop writes: each iteration runs `if c { body; yield v; }`, and
    /// without a filter the body and its yield alone. The loop and the filter's `if` span what they were written as,
    /// synthetically.
    /// </summary>
    public HirExpression VisitComprehension(ComprehensionExpression comprehension)
    {
        var span = Written(comprehension, out var grouped);
        var head = Over(comprehension.Clause);
        var choice = comprehension.Choice;
        var body = comprehension.IfWord is { } ifWord ? Filtered(ifWord, choice) : Yielding(choice.Then);
        return new HirCollect
        {
            Span = span,
            Grouped = grouped,
            Loop = new HirLoop { Span = Spans.Of(comprehension.Clause) with { Synthetic = true }, Head = head, Body = body },
        };
    }

    /// <summary>The loop body of a comprehension with a filter: the one `if` statement that yields where it holds.</summary>
    private HirBlock Filtered(Token ifWord, Choice choice)
    {
        var condition = choice.Condition;
        var span = Spans.Synthetic(condition.File, TextSpan.Cover(ifWord.Span, condition.Span));
        var filter = new HirIf { Span = span, Condition = Expression(condition), Then = Yielding(choice.Then), IfWord = ifWord };
        return new HirBlock { Span = filter.Then.Span with { Synthetic = true }, Statements = [new HirIfStatement { Span = span, If = filter }] };
    }

    /// <summary>A comprehension's body, its statements and then the yield of its value, which answers none itself.</summary>
    private HirBlock Yielding(Block body)
    {
        var at = body.Tail is { } tail ? tail.Span : body.Close?.Span ?? body.Span;
        var statements = Statements(body.Statements, () =>
            Add(new HirYield { Span = Spans.Synthetic(body.File, at), Value = body.Tail is { } value ? Expression(value) : null }));
        return new HirBlock { Span = Spans.Of(body), Statements = statements, Close = body.Close };
    }
}
