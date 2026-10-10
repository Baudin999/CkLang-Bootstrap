using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The node that declares a symbol settled by the scope, and the name it writes there; null for an open or a refused
/// symbol, which no one declaration settles.
/// </summary>
public sealed class SymbolNames : ISymbolVisitor<Declared?>
{
    private static readonly SymbolNames Instance = new();

    private SymbolNames()
    {
    }

    public static Declared? Of(Symbol symbol) => symbol.Accept(Instance);

    public Declared? VisitModule(ModuleSymbol symbol) => new(symbol.Files[0].Module, symbol.Files[0].Module.Name);

    public Declared? VisitFunction(FunctionSymbol symbol) => new(symbol.Function, symbol.Function.Name);

    public Declared? VisitOperation(OperationSymbol symbol) => new(symbol.Operation, symbol.Operation.Name);

    public Declared? VisitTraitMethod(TraitMethodSymbol symbol) => new(symbol.Method, symbol.Method.Name);

    public Declared? VisitParameter(ParameterSymbol symbol) => new(symbol.Parameter, symbol.Parameter.Name);

    public Declared? VisitLocal(LocalSymbol symbol) => new(symbol.Let.Binding, symbol.Let.Binding.Name);

    public Declared? VisitConst(ConstSymbol symbol) => new(symbol.Const.Binding, symbol.Const.Binding.Name);

    public Declared? VisitLoopVariable(LoopVariableSymbol symbol) => new(symbol.Variable, symbol.Variable.Name);

    public Declared? VisitBinding(BindingSymbol symbol) => new(symbol.Declaration, symbol.Name);

    public Declared? VisitWitness(WitnessSymbol symbol) => new(symbol.Attribute, symbol.Attribute.Name);

    public Declared? VisitRecord(RecordSymbol symbol) => new(symbol.Record.Head, symbol.Record.Head.Name);

    public Declared? VisitData(DataSymbol symbol) => new(symbol.Data.Head, symbol.Data.Head.Name);

    public Declared? VisitVariant(VariantSymbol symbol) => new(symbol.Variant.Head, symbol.Variant.Head.Name);

    public Declared? VisitField(FieldSymbol symbol) => new(symbol.Declaration, symbol.Declaration.Name);

    public Declared? VisitAlias(AliasSymbol symbol) => new(symbol.Alias, symbol.Alias.Name);

    public Declared? VisitLeaf(LeafSymbol symbol) => new(symbol.Leaf, symbol.Leaf.Name);

    public Declared? VisitNewtype(NewtypeSymbol symbol) => new(symbol.Newtype.Head, symbol.Newtype.Head.Name);

    public Declared? VisitTrait(TraitSymbol symbol) => new(symbol.Trait.Head, symbol.Trait.Head.Name);

    public Declared? VisitTypeParameter(TypeParameterSymbol symbol) => new(symbol.Declaration, symbol.Name);

    public Declared? VisitEffect(EffectSymbol symbol) => new(symbol.Effect, symbol.Effect.Name);

    public Declared? VisitOperator(OperatorSymbol symbol) => new(symbol.Operator, symbol.Operator.Glyph[0]);

    public Declared? VisitOpenVariant(OpenVariantSymbol symbol) => null;

    public Declared? VisitOpenCase(OpenCaseSymbol symbol) => null;

    public Declared? VisitOpenField(OpenFieldSymbol symbol) => null;

    public Declared? VisitOpenMethod(OpenMethodSymbol symbol) => null;

    public Declared? VisitOpenTraitMethod(OpenTraitMethodSymbol symbol) => null;

    public Declared? VisitUnresolved(UnresolvedSymbol symbol) => null;
}

/// <summary>The node that declares a symbol, and the token of the name it declares.</summary>
public readonly record struct Declared(HirNode Node, Token Name);
