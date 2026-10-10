using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Resolve;

/// <summary>The head a type symbol's declaration writes, with its type parameters: a record's, a data type's, a newtype's or a trait's; null for any other.</summary>
public sealed class SymbolHeads : ISymbolVisitor<HirTypeHead?>
{
    private static readonly SymbolHeads Instance = new();

    private SymbolHeads()
    {
    }

    public static HirTypeHead? Of(Symbol symbol) => symbol.Accept(Instance);

    public HirTypeHead? VisitModule(ModuleSymbol symbol) => null;

    public HirTypeHead? VisitFunction(FunctionSymbol symbol) => null;

    public HirTypeHead? VisitOperation(OperationSymbol symbol) => null;

    public HirTypeHead? VisitTraitMethod(TraitMethodSymbol symbol) => null;

    public HirTypeHead? VisitParameter(ParameterSymbol symbol) => null;

    public HirTypeHead? VisitLocal(LocalSymbol symbol) => null;

    public HirTypeHead? VisitConst(ConstSymbol symbol) => null;

    public HirTypeHead? VisitLoopVariable(LoopVariableSymbol symbol) => null;

    public HirTypeHead? VisitBinding(BindingSymbol symbol) => null;

    public HirTypeHead? VisitWitness(WitnessSymbol symbol) => null;

    public HirTypeHead? VisitRecord(RecordSymbol symbol) => symbol.Record.Head;

    public HirTypeHead? VisitData(DataSymbol symbol) => symbol.Data.Head;

    public HirTypeHead? VisitVariant(VariantSymbol symbol) => null;

    public HirTypeHead? VisitField(FieldSymbol symbol) => null;

    public HirTypeHead? VisitAlias(AliasSymbol symbol) => null;

    public HirTypeHead? VisitLeaf(LeafSymbol symbol) => null;

    public HirTypeHead? VisitNewtype(NewtypeSymbol symbol) => symbol.Newtype.Head;

    public HirTypeHead? VisitTrait(TraitSymbol symbol) => symbol.Trait.Head;

    public HirTypeHead? VisitTypeParameter(TypeParameterSymbol symbol) => null;

    public HirTypeHead? VisitEffect(EffectSymbol symbol) => null;

    public HirTypeHead? VisitOperator(OperatorSymbol symbol) => null;

    public HirTypeHead? VisitOpenVariant(OpenVariantSymbol symbol) => null;

    public HirTypeHead? VisitOpenCase(OpenCaseSymbol symbol) => null;

    public HirTypeHead? VisitOpenField(OpenFieldSymbol symbol) => null;

    public HirTypeHead? VisitOpenMethod(OpenMethodSymbol symbol) => null;

    public HirTypeHead? VisitOpenTraitMethod(OpenTraitMethodSymbol symbol) => null;

    public HirTypeHead? VisitUnresolved(UnresolvedSymbol symbol) => null;
}
