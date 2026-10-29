using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The lines `ckc hir --symbols` prints: one per name the project's files and config bear, in source order, as
/// `Main.ck:4:9 total -> local total Main.ck:3:9`: where the name is written, the name, and what it refers to, with
/// where that is declared; the lines of a file are in the order its names are written. A declaration refers to what it
/// declares. An open symbol lists what it may be, and a refused name prints its refusal. After the line of a local's
/// declaration, a line names the declaration that owns it, as `Main.ck:3:9 total in function main Main.ck:2:4`, and each
/// lambda prints its owner and what it captures, as `Main.ck:5:13 lambda in function main Main.ck:2:4 captures local
/// total Main.ck:3:9`. After the project's lines, each call of a stdlib operator's body on its witness, `trait.add(a,
/// b)`, prints the witness and the method it calls, unit by unit.
/// </summary>
public sealed class SymbolPrinter : ISymbolVisitor<string>
{
    private const string Or = " | ";

    /// <summary>The printer of a declared symbol, which needs no sink.</summary>
    private static readonly SymbolPrinter Instance = new(null);

    /// <summary>The sink that resolves where a refused name's refusal is, or null where no refused name prints.</summary>
    private readonly ErrorSink? _sink;

    private SymbolPrinter(ErrorSink? sink)
    {
        _sink = sink;
    }

    /// <summary>The lines of <paramref name="program"/>, whose refusals <paramref name="sink"/> holds.</summary>
    public static IEnumerable<string> Lines(HirProgram program, ErrorSink sink) => new SymbolPrinter(sink).Of(program);

    private IEnumerable<string> Of(HirProgram program) =>
        program.Files.Cast<HirNode>().Concat(program.Config is { } config ? [config] : []).Select(root => (root, Nodes(root)))
            .Concat(program.Stdlib.Select(unit => ((HirNode)unit, Nodes(unit).OfType<HirCall>().SelectMany(Witnessed))))
            .SelectMany(file => file.Item2.SelectMany(node => Of(file.Item1.Span.File, node)).OrderBy(line => line.Offset).Select(line => line.Text));

    /// <summary>The witness and the method of <paramref name="call"/> when it calls a method on an operator's witness, as `trait.add(a, b)`.</summary>
    private static IEnumerable<HirNode> Witnessed(HirCall call) =>
        call.Callee is HirField { Target: HirName { Symbol.Value: WitnessSymbol } witness } method ? [witness, method] : [];

    /// <summary>The lines of <paramref name="node"/>: each name it bears, then the owner of each local it declares, or the owner and the captures of a lambda.</summary>
    private IEnumerable<(int Offset, string Text)> Of(SourceText file, HirNode node) =>
        [
            .. node.Names().Select(named => (named.Name.Span.Start, $"{At(file, named.Name.Span.Start)} {named.Name.Text} -> {named.Symbol.Accept(this)}")),
            .. node.Owned().Select(owned => (owned.Name.Span.Start, $"{At(file, owned.Name.Span.Start)} {owned.Name.Text} in {Print(owned.Owner)}")),
            .. node is HirLambda lambda ? [(lambda.Span.Span.Start, Lambda(file, lambda))] : Array.Empty<(int, string)>(),
        ];

    private static string Lambda(SourceText file, HirLambda lambda) =>
        $"{At(file, lambda.Span.Span.Start)} lambda in {Print(lambda.Owner.Value)} captures "
        + (lambda.Captures.Value.Count == 0 ? "nothing" : string.Join(Or, lambda.Captures.Value.Select(Print)));

    /// <summary>`refusal error[E0301] at Main.ck:4:9: …`, a name the resolver refused.</summary>
    public static string Refusal(Diagnostic refusal, ErrorSink sink)
    {
        var place = sink.Resolve(refusal.At ?? throw new InvalidOperationException("a refused name has a place"));
        return $"refusal {(refusal.Code is { } code ? $"error[{code}]" : "error")} at {At(place.File, place.Span.Start)}: {refusal.Message}";
    }

    /// <summary><paramref name="symbol"/>, a symbol the resolver settled or left open: no refused name prints without its sink.</summary>
    public static string Print(Symbol symbol) => symbol.Accept(Instance);

    public string VisitModule(ModuleSymbol symbol) => $"module {symbol.Name}";

    public string VisitFunction(FunctionSymbol symbol) => Declared("function", symbol, symbol.Function.Name.Text);

    public string VisitOperation(OperationSymbol symbol) => Declared("operation", symbol, $"{symbol.Effect.Name.Text}::{symbol.Operation.Name.Text}");

    public string VisitTraitMethod(TraitMethodSymbol symbol) => Declared("method", symbol, $"{symbol.Trait.Head.Name.Text}::{symbol.Method.Name.Text}");

    public string VisitImplMethod(ImplMethodSymbol symbol) =>
        Declared("impl method", symbol, $"{symbol.Impl.Span.File.Slice(symbol.Impl.Trait.Span.Span)}::{symbol.Method.Name.Text}");

    public string VisitParameter(ParameterSymbol symbol) => Declared("parameter", symbol, symbol.Parameter.Name.Text);

    public string VisitLocal(LocalSymbol symbol) => Declared("local", symbol, symbol.Let.Binding.Name.Text);

    public string VisitConst(ConstSymbol symbol) => Declared("const", symbol, symbol.Const.Name.Text);

    public string VisitLoopVariable(LoopVariableSymbol symbol) => Declared("loop variable", symbol, symbol.Variable.Name.Text);

    public string VisitBinding(BindingSymbol symbol) => Declared("binding", symbol, symbol.Name.Text);

    public string VisitWitness(WitnessSymbol symbol) => Declared("witness", symbol, symbol.Attribute.Name.Text);

    public string VisitRecord(RecordSymbol symbol) => Declared("record", symbol, symbol.Record.Name.Text);

    public string VisitData(DataSymbol symbol) => Declared("data", symbol, symbol.Data.Head.Name.Text);

    public string VisitVariant(VariantSymbol symbol) => Declared("variant", symbol, $"{symbol.Data.Head.Name.Text}::{symbol.Variant.Head.Name.Text}");

    public string VisitField(FieldSymbol symbol) => Declared("field", symbol, $"{symbol.Record.Name.Text}.{symbol.Name}");

    public string VisitAlias(AliasSymbol symbol) => Declared("alias", symbol, symbol.Alias.Name.Text);

    public string VisitLeaf(LeafSymbol symbol) => Declared("leaf", symbol, symbol.Leaf.Name.Text);

    public string VisitNewtype(NewtypeSymbol symbol) => Declared("newtype", symbol, symbol.Newtype.Head.Name.Text);

    public string VisitTrait(TraitSymbol symbol) => Declared("trait", symbol, symbol.Trait.Head.Name.Text);

    public string VisitTypeParameter(TypeParameterSymbol symbol) => Declared("type parameter", symbol, symbol.Name.Text);

    public string VisitEffect(EffectSymbol symbol) => Declared("effect", symbol, symbol.Effect.Name.Text);

    public string VisitOperator(OperatorSymbol symbol) =>
        Declared("operator", symbol, $"{symbol.Operator.Fixity.Text} {string.Concat(symbol.Operator.Glyph.Select(token => token.Text))}");

    public string VisitOpenVariant(OpenVariantSymbol symbol) =>
        $"open {string.Join(Or, symbol.Candidates.Select(Print))}" + (symbol.Scoped is { } scoped ? $", else {Print(scoped)}" : string.Empty);

    public string VisitOpenCase(OpenCaseSymbol symbol) => $"open case {string.Join(Or, symbol.Candidates.Select(Print))}";

    public string VisitOpenField(OpenFieldSymbol symbol) => $"open {string.Join(Or, symbol.Candidates.Select(Print))}";

    public string VisitOpenMethod(OpenMethodSymbol symbol) => $"open {string.Join(Or, symbol.Candidates.Select(Print))}";

    public string VisitUnresolved(UnresolvedSymbol symbol) =>
        Refusal(symbol.Diagnostic, _sink ?? throw new InvalidOperationException("a refused name prints only with the sink that holds its refusal"));

    /// <summary><paramref name="node"/> and every node under it.</summary>
    private static IEnumerable<HirNode> Nodes(HirNode node) => node.Children.SelectMany(Nodes).Prepend(node);

    private static string Declared(string kind, Symbol symbol, string name)
    {
        var (node, token, _) = SymbolNames.Of(symbol)!.Value;
        return $"{kind} {name} {At(node.Span.File, token.Span.Start)}";
    }

    /// <summary>`Main.ck:4:9`: the file's name, without the folders around it, and the line and column of <paramref name="offset"/>.</summary>
    private static string At(SourceText file, int offset)
    {
        var (line, column) = file.Position(offset);
        return $"{Path.GetFileName(file.Path)}:{line}:{column}";
    }
}
