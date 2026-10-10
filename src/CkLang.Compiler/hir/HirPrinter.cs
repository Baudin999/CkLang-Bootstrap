using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The lines `ckc hir` prints: one per module header and one per item, each in a source-like spelling of the core
/// language. Every statement ends with `;`, so an `if` statement reads apart from a tail `if`. An operator, applied
/// through its trait or written out as an `if`, is wrapped in parentheses, which shows how the operands group now that
/// the written ones are gone. A loop is `loop for …` or `loop while&lt;N&gt; …`, a comprehension `collect loop …` with its `yield`, and an
/// append `append xs [a, b]`.
/// </summary>
public sealed class HirPrinter : IHirExpressionVisitor<string>, IHirStatementVisitor<string>, IHirItemVisitor<string>,
    IHirLoopHeadVisitor<string>
{
    private const string Separator = ", ";
    private const string Space = " ";
    private const string EmptyBlock = "{ }";

    private static readonly HirPrinter Printer = new();

    public static IEnumerable<string> Lines(HirProgram program)
    {
        foreach (var file in program.Files)
        {
            var module = file.Module;
            yield return $"mod {module.Name.Text}" + (module.Effect is { } effect ? $" provides {effect.Text}" : string.Empty);
            foreach (var item in file.Items)
            {
                yield return item.Accept(Printer);
            }
        }

        if (program.Config is { } config)
        {
            yield return $"config {{ {string.Join(Separator, config.Bindings.Select(binding => $"{binding.Effect.Text} <- {binding.Provider.Text}"))} }}";
        }
    }

    public string VisitFn(HirFn fn) =>
        $"fn {fn.Name.Text}{Generics(fn.Generics)}({Parameters(fn.Parameters)}){Where(fn.Where)}"
        + (fn.Row is { } row ? $" effect {string.Join(Separator, row.Effects.Select(Expression))}" : string.Empty)
        + $" -> {Type(fn.Returns)}" + (fn.Body is { } body ? Space + Block(body) : string.Empty);

    public string VisitConst(HirConst constant) => $"const {constant.Name.Text}: {Type(constant.Type)} = {Expression(constant.Value)};";

    public string VisitRecordDecl(HirRecordDecl record) =>
        $"{record.Keyword.Text} {record.Name.Text}{Generics(record.Generics)}" + (record.Fields is { } fields ? $" {{ {Parameters(fields)} }}" : string.Empty);

    public string VisitData(HirData data) =>
        $"data {data.Name.Text}{Generics(data.Generics)} {{ {string.Join(Space, data.Variants.Select(VisitRecordDecl))} }}";

    public string VisitEffect(HirEffect effect) => $"effect {effect.Name.Text} {Methods(effect.Operations)}";

    public string VisitTrait(HirTrait trait) =>
        $"trait {trait.Name.Text}{Generics(trait.Generics)}{Composes(trait.Composes)} {Methods(trait.Methods)}";

    public string VisitImpl(HirImpl impl) => $"impl{Generics(impl.Generics)} {Type(impl.Trait)}{Where(impl.Where)} {Methods(impl.Methods)}";

    public string VisitLeaf(HirLeaf leaf) => $"newtype {leaf.Name.Text} {Attributes(leaf.Attributes)}";

    public string VisitAlias(HirAlias alias) => $"type {alias.Name.Text} = {Type(alias.Target)}";

    public string VisitNewtype(HirNewtype newtype) => $"newtype {newtype.Name.Text}{Generics(newtype.Generics)}{Composes(newtype.Composes)}";

    public string VisitOperator(HirOperatorDecl declaration) =>
        $"operator {declaration.Fixity.Text} {string.Concat(declaration.Glyph.Select(token => token.Text))} {Attributes(declaration.Attributes)}"
        + $" ({Parameters(declaration.Parameters)}) -> {Type(declaration.Returns)} {Block(declaration.Body)}";

    public string VisitLet(HirLet let) => $"let {(let.Mut is null ? string.Empty : "mut ")}{let.Name.Text}: {Type(let.Type)} = {Expression(let.Value)}";

    public string VisitWrite(HirWrite write) => $"{Expression(write.Target)} with mut {Expression(write.Value)}";

    public string VisitAppend(HirAppend append) => $"append {Expression(append.Target)} {VisitList(append.Added)}";

    public string VisitLoop(HirLoop loop) => $"loop {loop.Head.Accept(this)} {Block(loop.Body)}";

    public string VisitOver(HirOver over) =>
        $"for {over.Value.Name.Text}{(over.Index is { } index ? Separator + index.Name.Text : string.Empty)} in {Expression(over.Iterable)}";

    public string VisitWhile(HirWhile loop) => $"while<{loop.Bound.Text}> {Expression(loop.Condition)}";

    public string VisitYield(HirYield yield) => yield.Value is { } value ? $"yield {Expression(value)}" : "yield";

    public string VisitIfStatement(HirIfStatement statement) => VisitIf(statement.If);

    public string VisitMatchStatement(HirMatchStatement statement) => VisitMatch(statement.Match);

    public string VisitInteger(HirInteger integer) => (integer.Sign?.Text ?? string.Empty) + integer.Literal.Text;

    public string VisitString(HirString literal) => literal.Literal.Text;

    public string VisitBool(HirBool literal) => literal.Word.Text;

    public string VisitList(HirList list) => $"[{string.Join(Separator, list.Elements.Select(Expression))}]";

    public string VisitRecord(HirRecord record) =>
        $"{Path(record.Name)} {{ {string.Join(Separator, record.Fields.Select(field => $"{field.Name.Text}: {Expression(field.Value)}"))} }}";

    public string VisitLambda(HirLambda lambda) => $"({string.Join(Separator, lambda.Parameters.Select(Parameter))}) => {Block(lambda.Body)}";

    /// <summary>An `if`; a written operator's `if`, as `a &amp;&amp; b` is, in parentheses as an applied operator is.</summary>
    public string VisitIf(HirIf conditional)
    {
        var text = $"if {Expression(conditional.Condition)} {Block(conditional.Then)}"
            + (conditional.Otherwise is { } otherwise ? $" else {Block(otherwise)}" : string.Empty);
        return conditional.Operator is null ? text : $"({text})";
    }

    public string VisitMatch(HirMatch match) =>
        $"match {Expression(match.Subject)} {{ {string.Join(Space, match.Arms.Select(arm => $"| {Pattern(arm.Pattern)}{Where(arm.Where)} => {Block(arm.Body)}"))} }}";

    public string VisitName(HirName name) => name.Name.Text;

    public string VisitApply(HirApply apply) => apply.Infix
        ? $"({string.Join($" {apply.Operator.Text} ", apply.Operands.Select(Expression))})"
        : $"({apply.Operator.Text}{Expression(apply.Operands[0])})";

    public string VisitTypeTest(HirTypeTest test) => $"({Expression(test.Subject)} is {(test.Negated ? "not " : string.Empty)}{Pattern(test.Pattern)})";

    public string VisitCoercion(HirCoercion coercion) => $"{Expression(coercion.Value)}::<{Type(coercion.Target)}>";

    public string VisitPath(HirPath path) => Path(path.Segments);

    public string VisitCall(HirCall call) => $"{Expression(call.Callee)}({string.Join(Separator, call.Arguments.Select(Expression))})";

    public string VisitField(HirField field) => $"{Expression(field.Target)}.{field.Name.Text}";

    public string VisitIndex(HirIndex index) => $"{Expression(index.Target)}[{Expression(index.Index)}]";

    public string VisitCollect(HirCollect collect) => $"collect {VisitLoop(collect.Loop)}";

    private string Expression(HirExpression expression) => expression.Accept(this);

    private string Block(HirBlock block)
    {
        IEnumerable<string> parts = [.. block.Statements.Select(statement => statement.Accept(this) + ";"),
            .. block.Tail is { } tail ? [Expression(tail)] : Array.Empty<string>()];
        var text = string.Join(Space, parts);
        return text.Length == 0 ? EmptyBlock : $"{{ {text} }}";
    }

    private string Methods(IEnumerable<HirFn> methods)
    {
        var text = string.Join(Space, methods.Select(VisitFn));
        return text.Length == 0 ? EmptyBlock : $"{{ {text} }}";
    }

    private string Attributes(IEnumerable<HirAttribute> attributes) =>
        $"{{ {string.Join(Separator, attributes.Select(attribute => $"{attribute.Name.Text}: " + (attribute.Value is { } value ? Expression(value) : Type(attribute.Type!))))} }}";

    /// <summary>
    /// What a pattern names: its integer, or its path and the values it binds, `Some(v)` or `Circle { r }`, or its bare
    /// name or binding, with each name joined after it.
    /// </summary>
    private string Pattern(HirPattern pattern)
    {
        var values = pattern.Values is { } list
            ? list.Open.Is(Syntax.OpenParen) ? $"({Parameters(list)})" : $" {{ {Parameters(list)} }}"
            : string.Empty;
        return (pattern.Literal is { } literal ? VisitInteger(literal) : string.Empty)
            + (pattern.Path is { } path ? Path(path) : string.Empty) + values
            + (pattern.Bare is { } bare ? Parameter(bare) : string.Empty)
            + string.Concat(pattern.Joined.Select(joined => $" {joined.Joiner.Text} {joined.Name.Text}"));
    }

    private static string Generics(HirParameterList? generics) => generics is null ? string.Empty : $"<{Parameters(generics)}>";

    private static string Parameters(HirParameterList list) => string.Join(Separator, list.Parameters.Select(Parameter));

    private static string Parameter(HirParameter parameter) => parameter.Name.Text + (parameter.Type is { } type ? $": {Type(type)}" : string.Empty);

    private static string Where(HirWhere? where) => where is null ? string.Empty : " where " + string.Join(Separator, where.Guards.Select(guard =>
        $"{guard.Name.Text} is " + string.Join(Space, guard.Types.Select(type => (type.Joiner is { } joiner ? joiner.Text + Space : string.Empty) + Type(type.Type)))));

    private static string Composes(HirComposes? composes) =>
        composes is null ? string.Empty : $" composes {string.Join(Separator, composes.Traits.Select(Argument))}";

    private static string Type(HirType type) =>
        type.Name.Text + Arguments(type.Arguments)
        + (type.Function is { } function ? $"({string.Join(Separator, function.Parameters.Select(Argument))}) -> {Type(function.Result)}" : string.Empty);

    private static string Arguments(IReadOnlyList<HirTypeArgument>? arguments) =>
        arguments is null ? string.Empty : $"<{string.Join(Separator, arguments.Select(Argument))}>";

    private static string Argument(HirTypeArgument argument) => argument.Type is { } type ? Type(type) : argument.Size!.Text;

    private static string Path(IEnumerable<HirPathSegment> segments) =>
        string.Join("::", segments.Select(segment => segment.Name.Text + Arguments(segment.Arguments)));
}
