using System.Text;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The lines `ckc hir` prints: one per module header and one per item, each in a source-like spelling of the core
/// language. Every statement ends with `;`, so an `if` statement reads apart from a tail `if`. An operator, applied
/// through its trait or written out as an `if`, is wrapped in parentheses, which shows how the operands group now that
/// the written ones are gone. A loop is `loop for …` or `loop while&lt;N&gt; …`, and a comprehension `collect loop …`
/// with its `yield`.
/// <para>
/// With spans, each file adds a first line, `file &lt;path&gt;`, and every node is printed after its mark,
/// `@line:column-line:column`, the end exclusive, where it was written: its own span, or for an expression written in
/// parentheses the outermost pair, which `+grouped` marks. `+synthetic` marks a node no source writes as it stands,
/// though the parentheses around it are written, and `+braceless` a block written without braces. The fields the plain print leaves out show too:
/// the glyph of an operator's `if`, as `(&amp;&amp; if a { b } else { false })`.
/// </para>
/// </summary>
public sealed class HirPrinter(bool spans) : IHirExpressionVisitor<string>, IHirStatementVisitor<string>, IHirItemVisitor<string>,
    IHirLoopHeadVisitor<string>, IHirPatternVisitor<string>, IHirAttributeVisitor<string>, IHirTypeVisitor<string>,
    IHirTypeArgumentVisitor<string>
{
    private const string Separator = ", ";
    private const string Space = " ";
    private const string EmptyBlock = "{ }";
    private const string Synthetic = "+synthetic";
    private const string Grouped = "+grouped";
    private const string Braceless = "+braceless";

    private static readonly HirPrinter Plain = new(spans: false);
    private static readonly HirPrinter WithSpans = new(spans: true);

    /// <summary>The lines of the project's files, its config file among them, each node marked with its span when <paramref name="withSpans"/>.</summary>
    public static IEnumerable<string> Lines(HirProgram program, bool withSpans)
    {
        var printer = withSpans ? WithSpans : Plain;
        foreach (var file in program.Files)
        {
            if (withSpans)
            {
                yield return printer.Mark(file, $"file {file.Span.File.Shown}");
            }

            var module = file.Module;
            var line = $"mod {module.Name.Text}";
            if (module.Effects.Count > 0)
            {
                var effects = string.Join(", ", module.Effects.Select(effect => effect.Text));
                line = $"{line} provides {effects}";
            }

            yield return printer.Mark(module, line);
            foreach (var item in file.Items)
            {
                yield return printer.Mark(item, item.Accept(printer));
            }
        }
    }

    /// <summary>A function: its head, the syscall a leaf of the kernel makes after its name, its signature and its body.</summary>
    public string VisitFn(HirFn fn)
    {
        var test = fn.Test ? "test " : string.Empty;
        var rec = fn.Rec is { } bound ? $"rec<{Expression(bound)}> " : string.Empty;
        var syscall = fn.Syscall is { } number ? $" {{ {Syntax.Syscall}: {number.Text} }} " : string.Empty;
        var body = fn.Body is { } block ? Space + Block(block) : string.Empty;
        return $"{test}fn {rec}{fn.Key}{syscall}{Signature(fn.Signature)}{body}";
    }

    public string VisitConst(HirConst constant) => $"const {constant.Name.Text}: {Type(constant.Type)} = {Expression(constant.Value)};";

    /// <summary>The config file's value, which the record `Config` types.</summary>
    public string VisitConfig(HirConfig config) => $"config: {Type(config.Type)} = {Expression(config.Value)}";

    /// <summary>A record: its head, with the type parameters it declares, and its fields.</summary>
    public string VisitRecordDecl(HirRecordDecl record) => $"record {Head(record.Head)}{Fields(record.Fields)}";

    public string VisitData(HirData data) =>
        $"data {Head(data.Head)} {{ {string.Join(Space, data.Variants.Select(variant => Mark(variant, $"| {Head(variant.Head)}{Fields(variant.Fields)}")))} }}";

    public string VisitEffect(HirEffect effect) => $"effect {effect.Name.Text} {Methods(effect.Operations)}";

    public string VisitTrait(HirTrait trait) => $"trait {Head(trait.Head)}{Composes(trait.Composes)}{Where(trait.Where)} {Members(trait.Fields.Select(Parameter), trait.Methods)}";

    /// <summary>An impl, and the state its methods read, `with state Counter`, when it names one.</summary>
    public string VisitImpl(HirImpl impl) => $"impl {Type(impl.Trait)}{Where(impl.Where)}"
        + (impl.State is { } state ? $" with state {state.Name.Text}" : string.Empty) + $" {Members(impl.Fields.Select(VisitPart), impl.Methods)}";

    /// <summary>A type as the source would write it, without marks: `Area&lt;Rect&gt;`.</summary>
    public static string Written(HirType type) => Plain.Type(type);

    /// <summary>A segment of a path as it is written, its type arguments printed from its nodes, as `Receive&lt;Counter, Tick&gt;`.</summary>
    public static string Written(HirPathSegment segment) => Plain.Path([segment]);

    /// <summary>A mock: each field of its state, as a `let` is, then each of its functions.</summary>
    public string VisitMock(HirMock mock)
    {
        var fields = mock.State.Fields.Select(Field);
        var functions = mock.Functions.Select(function => Mark(function, VisitFn(function)));
        var members = string.Join(Space, fields.Concat(functions));
        return members.Length == 0 ? $"mock {EmptyBlock}" : $"mock {{ {members} }}";
    }

    /// <summary>The state of a type, an actor's: each field, as a `let` is.</summary>
    public string VisitState(HirState state) => $"state {state.Name.Text} {{ {string.Join(Space, state.Fields.Select(Field))} }}";

    /// <summary>A field of a mock's state or of a type's, as a `let` is.</summary>
    private string Field(HirStateField field) =>
        Mark(field, $"let {(field.Mut is null ? string.Empty : "mut ")}{field.Name.Text}: {Type(field.Type)} = {Expression(field.Value)};");

    /// <summary>A leaf: each attribute, and its literal marked as the expression it was written as is.</summary>
    public string VisitLeaf(HirLeaf leaf) => $"newtype {leaf.Name.Text} {{ {string.Join(Separator, leaf.Attributes.Select(attribute =>
        Mark(attribute, $"{attribute.Name.Text}: {Mark(Spans.Written(attribute.Span.File, attribute.Literal.Span), null, attribute.Literal.Text)}")))} }}";

    public string VisitAlias(HirAlias alias) => $"type {Head(alias.Head)} = {Type(alias.Target)}";

    /// <summary>A distinct type: its head, `{ terminated: true }` of a type of the kernel, its representation and its derive.</summary>
    public string VisitDistinct(HirDistinct distinct)
    {
        var terminated = distinct.Terminated ? $" {{ {Syntax.Terminated}: {Syntax.True} }}" : string.Empty;
        return $"newtype {Head(distinct.Head)}{terminated} = {Type(distinct.Representation)}{Derive(distinct)}";
    }

    /// <summary>The `derive` of <paramref name="distinct"/> after a space, `derive(*)` or each trait it names; nothing when it writes none.</summary>
    private string Derive(HirDistinct distinct) => distinct.Derive switch
    {
        null => string.Empty,
        HirDeriveEvery every => Space + Mark(every, Syntax.DeriveAll),
        HirDeriveTraits listed => Space + Mark(listed, $"{Syntax.Derive}({Traits(listed.Traits)})"),
        _ => throw new InvalidOperationException($"compiler bug: a derive of the kind {distinct.Derive.GetType().Name}"),
    };

    public string VisitNewtype(HirNewtype newtype) => $"newtype {Head(newtype.Head)}";

    public string VisitOperator(HirOperatorDecl declaration) =>
        $"operator {declaration.Fixity.Text} {string.Concat(declaration.Glyph.Select(token => token.Text))} {Attributes(declaration.Attributes)}"
        + $" {Signature(declaration.Signature)} {Block(declaration.Body)}";

    public string VisitValue(HirValueAttribute attribute) => $"{attribute.Name.Text}: {Expression(attribute.Value)}";

    public string VisitType(HirTypeAttribute attribute) => $"{attribute.Name.Text}: {Type(attribute.Type)}";

    public string VisitLet(HirLet let) => $"let {(let.Mut is null ? string.Empty : "mut ")}{Binding(let.Binding)}";

    public string VisitWrite(HirWrite write) => $"mut {Expression(write.Target)} with {Expression(write.Value)}";

    public string VisitCallStatement(HirCallStatement statement) => Expression(statement.Performed);

    public string VisitUpdate(HirUpdate update) =>
        $"mut {Expression(update.Target)} with {FieldValues(update.Fields)}";

    public string VisitRegion(HirRegion region) => $"mut {(region.Limit is { } limit ? Expression(limit) + Space : string.Empty)}{Block(region.Body)}";

    public string VisitLoop(HirLoop loop) => $"loop {Mark(loop.Head, loop.Head.Accept(this))} {Block(loop.Body)}";

    public string VisitOver(HirOver over) =>
        $"{(over.Mut is null ? string.Empty : "mut ")}for {Variable(over.Value)}{(over.Index is { } index ? Separator + Variable(index) : string.Empty)} in {Expression(over.Iterable)}";

    public string VisitWhile(HirWhile loop) => $"while<{Expression(loop.Bound)}> {Expression(loop.Condition)}";

    public string VisitYield(HirYield yield) => yield.Value is { } value ? $"yield {Expression(value)}" : "yield";

    /// <summary>The statement's `if`, which shares its span, so its mark is the statement's.</summary>
    public string VisitIfStatement(HirIfStatement statement) => VisitIf(statement.If);

    /// <summary>The statement's `match`, which shares its span, so its mark is the statement's.</summary>
    public string VisitMatchStatement(HirMatchStatement statement) => VisitMatch(statement.Match);

    public string VisitInteger(HirInteger integer) => (integer.Sign?.Text ?? string.Empty) + integer.Literal.Text;

    public string VisitMarked(HirMarked marked) =>
        (marked.Sign?.Text ?? string.Empty) + (marked.Prefix?.Text ?? string.Empty) + marked.Literal.Text + (marked.Suffix?.Text ?? string.Empty);

    public string VisitFraction(HirFraction fraction) => (fraction.Sign?.Text ?? string.Empty) + fraction.Literal.Text;

    public string VisitString(HirString literal) => literal.Literal.Text;

    public string VisitChar(HirChar literal) => literal.Literal.Text;

    public string VisitBool(HirBool literal) => literal.Word.Text;

    public string VisitList(HirList list) => $"[{string.Join(Separator, list.Elements.Select(Expression))}]";

    public string VisitRecord(HirRecord record) =>
        $"{Path(record.Name)} {FieldValues(record.Fields)}";

    /// <summary>The `{ name: value, … }` of a record literal or of a write's field list.</summary>
    private string FieldValues(IEnumerable<HirFieldValue> fields) =>
        $"{{ {string.Join(Separator, fields.Select(field => Mark(field, $"{field.Name.Text}: {Expression(field.Value)}")))} }}";

    public string VisitLambda(HirLambda lambda) => Lambda(lambda.Parameters, lambda.Body);

    /// <summary>A lambda, or a lambda step, as written: its parameters in parentheses, then its body after `=&gt;`.</summary>
    private string Lambda(IReadOnlyList<HirLambdaParameter> parameters, HirBlock body) =>
        $"({string.Join(Separator, parameters.Select(Parameter))}) => {Block(body)}";

    /// <summary>An `if`; a written operator's `if`, as `a &amp;&amp; b` is, in parentheses as an applied operator is, with its glyph when spans show.</summary>
    public string VisitIf(HirIf conditional)
    {
        var text = $"if {Expression(conditional.Condition)} {Block(conditional.Then)}"
            + (conditional.Otherwise is { } otherwise ? $" else {Block(otherwise)}" : string.Empty);
        return !conditional.Operator ? text : spans ? $"({conditional.Word.Text} {text})" : $"({text})";
    }

    public string VisitMatch(HirMatch match) =>
        $"{(match.Mut is null ? string.Empty : "mut ")}match {Expression(match.Subject)} {{ {string.Join(Space, match.Arms.Select(arm =>
            Mark(arm, $"| {Pattern(arm.Pattern)}{Where(arm.Where)} => {Block(arm.Body)}")))} }}";

    public string VisitName(HirName name) => name.Name.Text;

    /// <summary>
    /// A pipe in parentheses, as an applied operator is: its first value, then each step after its `|&gt;`. A step by its
    /// name is its call on the value coming down, which prints as `_`.
    /// </summary>
    public string VisitPipe(HirPipe pipe)
    {
        var printed = new StringBuilder("(");
        printed.Append(Expression(pipe.Operand));
        foreach (var step in pipe.Steps)
        {
            printed.Append(" |> ");
            printed.Append(Mark(step, Step(step)));
        }

        printed.Append(')');
        return printed.ToString();
    }

    /// <summary>A step: a lambda step as the lambda it is written as, a step by its name as its call.</summary>
    private string Step(HirPipeStep step)
    {
        if (step is HirLambdaStep lambda)
        {
            return Lambda(lambda.Parameters, lambda.Body);
        }

        return Expression(((HirNamedStep)step).Call);
    }

    public string VisitPiped(HirPiped piped) => "_";

    public string VisitApply(HirApply apply) => apply.Second is { } second
        ? $"({Expression(apply.First)} {apply.Operator.Text} {Expression(second)})"
        : $"({apply.Operator.Text}{Expression(apply.First)})";

    public string VisitTypeTest(HirTypeTest test) => $"({Expression(test.Subject)} is {(test.Negated ? "not " : string.Empty)}{Pattern(test.Pattern)})";

    public string VisitCoercion(HirCoercion coercion) => $"{Expression(coercion.Value)}::<{Type(coercion.Target)}>";

    public string VisitPath(HirPath path) => Path(path.Segments);

    public string VisitCall(HirCall call) => $"{Expression(call.Callee)}({string.Join(Separator, call.Arguments.Select(Expression))})";

    public string VisitField(HirField field) => $"{Expression(field.Target)}.{field.Name.Text}{Arguments(field.Arguments)}";

    public string VisitMockMember(HirMockMember read) => $"{read.Module.Text}::mock.{read.Member.Text}";

    public string VisitIndex(HirIndex index) => $"{Expression(index.Target)}[{Expression(index.Index)}]";

    public string VisitCollect(HirCollect collect) => $"collect {Mark(collect.Loop, VisitLoop(collect.Loop))}";

    public string VisitAwait(HirAwait awaited) =>
        $"await {{ {VisitLet(awaited.Asked)}; Some({VisitBinding(awaited.Ticket)}) of {awaited.Asked.Binding.Name.Text}; stop {awaited.Point}; {Expression(awaited.Answer)} }}";

    public string VisitLiteral(HirLiteralPattern pattern) => Expression(pattern.Literal);

    /// <summary>A variant or a record by its path, with the pattern of its value, `Some(v)`, or of its fields, `Circle { r }`.</summary>
    public string VisitVariant(HirVariantPattern pattern) => Path(pattern.Path) + (pattern.Values is { } values
        ? values.Braced ? Space + Mark(values, $"{{ {PatternFields(values)} }}") : Mark(values, $"({PatternFields(values)})")
        : string.Empty);

    /// <summary>Each pattern of <paramref name="values"/>, a field's after its name unless it is the field alone.</summary>
    private string PatternFields(HirPatternList values) => string.Join(Separator, values.Fields.Select(field =>
        Mark(field, (field.Name is { } name && !field.Alone ? $"{name.Text}: " : string.Empty) + Pattern(field.Pattern))));

    public string VisitBinding(HirBindingPattern pattern) => pattern.Name.Text + (pattern.Type is { } type ? $": {Type(type)}" : string.Empty);

    public string VisitDiscard(HirDiscardPattern pattern) => Bare(pattern);

    public string VisitCase(HirCasePattern pattern) => Bare(pattern);

    /// <summary>`_` or a case named bare, with each name joined after it.</summary>
    private string Bare(HirBarePattern pattern) =>
        pattern.Name.Text + string.Concat(pattern.Joined.Select(joined => Space + Mark(joined, $"{joined.Joiner.Text} {joined.Name.Text}")));

    /// <summary>The name of <paramref name="type"/> as it is written, through its module when it is, with its arguments.</summary>
    public string VisitNamed(HirNamedType type)
    {
        var written = Syntax.Path([.. type.Through.Select(name => name.Text), type.Name.Text]);
        return written + Arguments(type.Arguments);
    }

    public string VisitFunction(HirFnType type) => $"{Syntax.FnType}({string.Join(Separator, type.Parameters.Select(Type))}) {Syntax.Arrow} {Type(type.Result)}";

    /// <summary>A union prints each side in the order it is written, a side that is a union itself in parentheses.</summary>
    public string VisitUnion(HirUnionType type) =>
        string.Join($" {Syntax.Or} ", type.Sides.Select(side => side is HirUnionType ? $"({Type(side)})" : Type(side)));

    public string VisitType(HirType type) => Type(type);

    public string VisitSize(HirSize size) => Mark(size, size.Literal.Text);

    public string VisitText(HirText text) => Mark(text, text.Literal.Text);

    public string VisitOperation(HirSizeOperation operation) =>
        Mark(operation, $"{operation.Left.Accept(this)} {operation.Operator.Text} {operation.Right.Accept(this)}");

    public string VisitPart(HirPart part) =>
        Mark(part, $"{part.Written}: {part.Value.Accept(this)}");

    /// <summary>
    /// <paramref name="text"/>, the print of <paramref name="node"/>, after its mark when spans show: where it starts and
    /// ends, and whether it is synthetic or grouped.
    /// </summary>
    private string Mark(HirNode node, string text, string? flag = null) =>
        Mark(node.Span, node is HirExpression expression ? expression.Parens.Value : null, text, flag);

    /// <summary><paramref name="text"/> after the mark of <paramref name="written"/>, or of <paramref name="parens"/> around it, when spans show.</summary>
    private string Mark(HirSpan written, HirSpan? parens, string text, string? flag = null)
    {
        if (!spans)
        {
            return text;
        }

        var span = parens ?? written;
        var (startLine, startColumn) = span.File.Position(span.Span.Start);
        var (endLine, endColumn) = span.File.Position(span.Span.End);
        var flags = (written.Synthetic ? Synthetic : string.Empty) + (parens is null ? string.Empty : Grouped) + flag;
        return $"@{startLine}:{startColumn}-{endLine}:{endColumn}{flags} {text}";
    }

    private string Expression(HirExpression expression) => Mark(expression, expression.Accept(this));

    private string Type(HirType type) => Mark(type, type.Accept(this));

    private string Pattern(HirPattern pattern) => Mark(pattern, pattern.Accept(this));

    private string Binding(HirBinding binding)
    {
        var written = binding.Type is { } type ? $": {Type(type)}" : string.Empty;
        return Mark(binding, $"{binding.Name.Text}{written} = {Expression(binding.Value)}");
    }

    private string Variable(HirLoopVariable variable) => Mark(variable, variable.Name.Text);

    private string Block(HirBlock block)
    {
        IEnumerable<string> parts = [.. block.Statements.Select(statement => Mark(statement, statement.Accept(this)) + ";"),
            .. block.Tail is { } tail ? [Expression(tail)] : Array.Empty<string>()];
        var text = string.Join(Space, parts);
        return Mark(block, text.Length == 0 ? EmptyBlock : $"{{ {text} }}", block.Close is null ? Braceless : null);
    }

    private string Methods(IEnumerable<HirFn> methods) => Members([], methods);

    /// <summary>The block of a trait or an impl: its <paramref name="fields"/>, printed, then its methods.</summary>
    private string Members(IEnumerable<string> fields, IEnumerable<HirFn> methods)
    {
        var text = string.Join(Space, fields.Concat(methods.Select(method => Mark(method, VisitFn(method)))));
        return text.Length == 0 ? EmptyBlock : $"{{ {text} }}";
    }

    private string Attributes(IEnumerable<HirAttribute> attributes) =>
        $"{{ {string.Join(Separator, attributes.Select(attribute => Mark(attribute, attribute.Accept(this))))} }}";

    /// <summary>A function's or an operator's signature: generics, parameters, `where`, effect row and result.</summary>
    private string Signature(HirSignature signature) => Mark(signature,
        $"{Generics(signature.Generics)}{Mark(signature.Parameters, $"({Parameters(signature.Parameters)})")}{Where(signature.Where)}"
        + (signature.Row is { } row ? Space + Mark(row, $"effect {string.Join(Separator, row.Effects.Select(EffectName))}") : string.Empty)
        + $" -> {Type(signature.Returns)}");

    /// <summary>The fields of a record or a variant, after a space; nothing for a variant without any.</summary>
    private string Fields(HirParameterList<HirFieldDecl>? fields) => fields is null ? string.Empty : Space + Mark(fields, $"{{ {Parameters(fields)} }}");

    private string Head<TParameter>(HirTypeHead<TParameter> head)
        where TParameter : HirParameter => Mark(head, head.Name.Text + Generics(head.Generics));

    private string Generics<TParameter>(HirParameterList<TParameter>? generics)
        where TParameter : HirParameter => generics is null ? string.Empty : Mark(generics, $"<{Parameters(generics)}>");

    private string Parameters<TParameter>(HirParameterList<TParameter> list)
        where TParameter : HirParameter => string.Join(Separator, list.Parameters.Select(Parameter));

    private string Parameter(HirParameter parameter)
    {
        var text = parameter.Name.Text;
        if (parameter is HirLocalParameter { IsMut: true })
        {
            text = $"mut {text}";
        }

        if (parameter.Type is { } type)
        {
            text = $"{text}: {Type(type)}";
        }

        if (parameter is HirTypeParameter { Default: { } fallback })
        {
            text = $"{text} = {fallback.Accept(this)}";
        }

        return Mark(parameter, text);
    }

    private string Where(HirWhere? where)
    {
        if (where is null)
        {
            return string.Empty;
        }

        var guards = where.Guards.Select(Guard);
        var bounds = where.Bounds.Select(bound => Mark(bound, $"{bound.Left.Accept(this)} {bound.Glyph} {bound.Right.Accept(this)}"));
        return Space + Mark(where, "where " + string.Join(Separator, guards.Concat(bounds)));
    }

    private string Guard(HirGuard guard) =>
        Mark(guard, $"{guard.Name.Text} is {Type(guard.First)}" + string.Concat(guard.Joined.Select(joined => Space + Mark(joined, $"{joined.Joiner.Text} {Type(joined.Type)}"))));

    private string Composes(HirTraitList? composes) =>
        composes is null ? string.Empty : Space + Mark(composes, $"composes {Traits(composes)}");

    /// <summary>The traits of <paramref name="traits"/>, joined.</summary>
    private string Traits(HirTraitList traits) => string.Join(Separator, traits.Traits.Select(Type));

    private string Arguments(IReadOnlyList<HirTypeArgument>? arguments) =>
        arguments is null ? string.Empty : $"<{string.Join(Separator, arguments.Select(argument => argument.Accept(this)))}>";

    private string Path(IEnumerable<HirPathSegment> segments) =>
        string.Join("::", segments.Select(segment => Mark(segment, segment.Name.Text + Arguments(segment.Arguments))));

    private string EffectName(HirEffectName effect) =>
        Mark(effect, string.Join("::", effect.Segments.Select(segment => Mark(segment, segment.Name.Text))));
}
