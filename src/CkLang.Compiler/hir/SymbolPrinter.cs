using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The lines `ckc hir --symbols` prints: one per name the project's files and config bear, in source order, as
/// `Main.ck:4:9 total -> local total Main.ck:3:9`: where the name is written, the name, and what it refers to, with
/// where that is declared; the lines of a file are in the order its names are written. A declaration refers to what it declares. An open symbol lists what it may be, and a refused
/// name prints its refusal.
/// </summary>
public sealed class SymbolPrinter : ISymbolVisitor<string>
{
    private const string Or = " | ";

    private static readonly SymbolPrinter Instance = new();

    private SymbolPrinter()
    {
    }

    public static IEnumerable<string> Lines(HirProgram program) =>
        program.Files.Cast<HirNode>().Concat(program.Config is { } config ? [config] : [])
            .SelectMany(root => Walk(root).OrderBy(named => named.Name.Span.Start).Select(named =>
                $"{At(root.Span.File, named.Name.Span.Start)} {named.Name.Text} -> {Print(named.Symbol)}"));

    /// <summary>`refusal error[E0301] at Main.ck:4:9: …`, a name the resolver refused.</summary>
    public static string Refusal(Diagnostic refusal) =>
        $"refusal {(refusal.Code is { } code ? $"error[{code}]" : "error")} at {At(refusal.Source, refusal.Span.Start)}: {refusal.Message}";

    public static string Print(Symbol symbol) => symbol.Accept(Instance);

    public string VisitModule(ModuleSymbol symbol) => $"module {symbol.Name}";

    public string VisitFunction(FunctionSymbol symbol) => Declared("function", symbol, symbol.Function.Name.Text);

    public string VisitOperation(OperationSymbol symbol) => Declared("operation", symbol, $"{symbol.Effect.Name.Text}::{symbol.Operation.Name.Text}");

    public string VisitTraitMethod(TraitMethodSymbol symbol) => Declared("method", symbol, $"{symbol.Trait.Head.Name.Text}::{symbol.Method.Name.Text}");

    public string VisitImplMethod(ImplMethodSymbol symbol) =>
        Declared("impl method", symbol, $"{symbol.Impl.Span.File.Slice(symbol.Impl.Trait.Span.Span)}::{symbol.Method.Name.Text}");

    public string VisitParameter(ParameterSymbol symbol) => Declared("parameter", symbol, symbol.Parameter.Name.Text);

    public string VisitLocal(LocalSymbol symbol) => Declared("local", symbol, symbol.Let.Binding.Name.Text);

    public string VisitConst(ConstSymbol symbol) => Declared("const", symbol, symbol.Const.Binding.Name.Text);

    public string VisitLoopVariable(LoopVariableSymbol symbol) => Declared("loop variable", symbol, symbol.Variable.Name.Text);

    public string VisitBinding(BindingSymbol symbol) => Declared("binding", symbol, symbol.Name.Text);

    public string VisitWitness(WitnessSymbol symbol) => Declared("witness", symbol, symbol.Attribute.Name.Text);

    public string VisitRecord(RecordSymbol symbol) => Declared("record", symbol, symbol.Record.Head.Name.Text);

    public string VisitData(DataSymbol symbol) => Declared("data", symbol, symbol.Data.Head.Name.Text);

    public string VisitVariant(VariantSymbol symbol) => Declared("variant", symbol, $"{symbol.Data.Head.Name.Text}::{symbol.Variant.Head.Name.Text}");

    public string VisitField(FieldSymbol symbol) => Declared("field", symbol, $"{symbol.Record.Head.Name.Text}.{symbol.Name}");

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

    public string VisitOpenCase(OpenCaseSymbol symbol) =>
        symbol.Candidates.Count == 0 ? "open case, of nothing declared" : $"open case {string.Join(Or, symbol.Candidates.Select(Print))}";

    public string VisitOpenField(OpenFieldSymbol symbol) => Open("field", symbol.Candidates);

    public string VisitOpenMethod(OpenMethodSymbol symbol) => Open("method", symbol.Candidates);

    public string VisitUnresolved(UnresolvedSymbol symbol) => Refusal(symbol.Diagnostic);

    /// <summary>`open field Point.x … | field Circle.x …`, or `open field, of nothing declared` when nothing declared bears its name.</summary>
    private static string Open(string kind, IEnumerable<Symbol> candidates) =>
        candidates.Any() ? $"open {string.Join(Or, candidates.Select(Print))}" : $"open {kind}, of nothing declared";

    /// <summary>Each name <paramref name="node"/> or a node under it bears, with its symbol.</summary>
    private static IEnumerable<(Token Name, Symbol Symbol)> Walk(HirNode node) => node.Names().Concat(node.Children.SelectMany(Walk));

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
