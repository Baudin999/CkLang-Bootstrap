namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A symbol visitor that answers <see cref="Otherwise"/> for every kind it does not handle itself, for a pass that
/// reads a few kinds and treats the rest alike.
/// </summary>
public abstract class SymbolDefault<T> : ISymbolVisitor<T>
{
    public virtual T VisitModule(ModuleSymbol symbol) => Otherwise(symbol);

    public virtual T VisitNamespace(NamespaceSymbol symbol) => Otherwise(symbol);

    public virtual T VisitFunction(FunctionSymbol symbol) => Otherwise(symbol);

    public virtual T VisitOperation(OperationSymbol symbol) => Otherwise(symbol);

    public virtual T VisitTraitMethod(TraitMethodSymbol symbol) => Otherwise(symbol);

    public virtual T VisitImplMethod(ImplMethodSymbol symbol) => Otherwise(symbol);

    public virtual T VisitMockFunction(MockFunctionSymbol symbol) => Otherwise(symbol);

    public virtual T VisitStateField(StateFieldSymbol symbol) => Otherwise(symbol);

    public virtual T VisitParameter(ParameterSymbol symbol) => Otherwise(symbol);

    public virtual T VisitLocal(LocalSymbol symbol) => Otherwise(symbol);

    public virtual T VisitConst(ConstSymbol symbol) => Otherwise(symbol);

    public virtual T VisitLoopVariable(LoopVariableSymbol symbol) => Otherwise(symbol);

    public virtual T VisitBinding(BindingSymbol symbol) => Otherwise(symbol);

    public virtual T VisitWitness(WitnessSymbol symbol) => Otherwise(symbol);

    public virtual T VisitRecord(RecordSymbol symbol) => Otherwise(symbol);

    public virtual T VisitData(DataSymbol symbol) => Otherwise(symbol);

    public virtual T VisitVariant(VariantSymbol symbol) => Otherwise(symbol);

    public virtual T VisitField(FieldSymbol symbol) => Otherwise(symbol);

    public virtual T VisitAlias(AliasSymbol symbol) => Otherwise(symbol);

    public virtual T VisitLeaf(LeafSymbol symbol) => Otherwise(symbol);

    public virtual T VisitNewtype(NewtypeSymbol symbol) => Otherwise(symbol);

    public virtual T VisitDistinct(DistinctSymbol symbol) => Otherwise(symbol);

    public virtual T VisitTrait(TraitSymbol symbol) => Otherwise(symbol);

    public virtual T VisitTraitField(TraitFieldSymbol symbol) => Otherwise(symbol);

    public virtual T VisitTypeParameter(TypeParameterSymbol symbol) => Otherwise(symbol);

    public virtual T VisitEffect(EffectSymbol symbol) => Otherwise(symbol);

    public virtual T VisitOperator(OperatorSymbol symbol) => Otherwise(symbol);

    public virtual T VisitOpenVariant(OpenVariantSymbol symbol) => Otherwise(symbol);

    public virtual T VisitOpenCase(OpenCaseSymbol symbol) => Otherwise(symbol);

    public virtual T VisitOpenField(OpenFieldSymbol symbol) => Otherwise(symbol);

    public virtual T VisitOpenMethod(OpenMethodSymbol symbol) => Otherwise(symbol);

    public virtual T VisitArithmetic(ArithmeticSymbol symbol) => Otherwise(symbol);

    public virtual T VisitOpenLiteral(OpenLiteralSymbol symbol) => Otherwise(symbol);

    public virtual T VisitUnresolved(UnresolvedSymbol symbol) => Otherwise(symbol);

    /// <summary>What every kind the visitor does not handle answers.</summary>
    protected abstract T Otherwise(Symbol symbol);
}
