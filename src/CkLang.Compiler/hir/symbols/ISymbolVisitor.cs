namespace CkLang.Compiler.Hir.Symbols;

/// <summary>One method per symbol, so a new one is a compile error in every pass until it handles it.</summary>
public interface ISymbolVisitor<out T>
{
    T VisitModule(ModuleSymbol symbol);
    T VisitNamespace(NamespaceSymbol symbol);
    T VisitFunction(FunctionSymbol symbol);
    T VisitOperation(OperationSymbol symbol);
    T VisitTraitMethod(TraitMethodSymbol symbol);
    T VisitImplMethod(ImplMethodSymbol symbol);
    T VisitMockFunction(MockFunctionSymbol symbol);
    T VisitStateField(StateFieldSymbol symbol);
    T VisitParameter(ParameterSymbol symbol);
    T VisitLocal(LocalSymbol symbol);
    T VisitConst(ConstSymbol symbol);
    T VisitLoopVariable(LoopVariableSymbol symbol);
    T VisitBinding(BindingSymbol symbol);
    T VisitWitness(WitnessSymbol symbol);
    T VisitRecord(RecordSymbol symbol);
    T VisitData(DataSymbol symbol);
    T VisitVariant(VariantSymbol symbol);
    T VisitField(FieldSymbol symbol);
    T VisitAlias(AliasSymbol symbol);
    T VisitLeaf(LeafSymbol symbol);
    T VisitNewtype(NewtypeSymbol symbol);
    T VisitDistinct(DistinctSymbol symbol);
    T VisitTrait(TraitSymbol symbol);
    T VisitTraitField(TraitFieldSymbol symbol);
    T VisitTypeParameter(TypeParameterSymbol symbol);
    T VisitEffect(EffectSymbol symbol);
    T VisitOperator(OperatorSymbol symbol);
    T VisitOpenVariant(OpenVariantSymbol symbol);
    T VisitOpenCase(OpenCaseSymbol symbol);
    T VisitOpenField(OpenFieldSymbol symbol);
    T VisitOpenMethod(OpenMethodSymbol symbol);
    T VisitArithmetic(ArithmeticSymbol symbol);
    T VisitOpenLiteral(OpenLiteralSymbol symbol);
    T VisitUnresolved(UnresolvedSymbol symbol);
}
