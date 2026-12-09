using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// The node that declares a symbol settled by the scope, the name it writes there, and the head of a record, a data
/// type, a newtype or a trait, with its type parameters; null for an open or a refused symbol, which no one declaration
/// settles.
/// </summary>
public sealed class SymbolNames : ISymbolVisitor<Declared?>
{
    private static readonly SymbolNames Instance = new();

    private SymbolNames()
    {
    }

    public static Declared? Of(Symbol symbol) => symbol.Accept(Instance);

    public Declared? VisitModule(ModuleSymbol symbol) => new(symbol.Files[0].Module, symbol.Files[0].Module.Name);

    public Declared? VisitNamespace(NamespaceSymbol symbol) => new(symbol.First, symbol.First.Name);

    public Declared? VisitFunction(FunctionSymbol symbol) => new(symbol.Function, symbol.Function.Name);

    public Declared? VisitOperation(OperationSymbol symbol) => new(symbol.Operation, symbol.Operation.Name);

    public Declared? VisitTraitMethod(TraitMethodSymbol symbol) => new(symbol.Method, symbol.Method.Name);

    public Declared? VisitImplMethod(ImplMethodSymbol symbol) => new(symbol.Method, symbol.Method.Name);

    public Declared? VisitMockFunction(MockFunctionSymbol symbol) => new(symbol.Function, symbol.Function.Name);

    public Declared? VisitStateField(StateFieldSymbol symbol) => new(symbol.Field, symbol.Field.Name);

    public Declared? VisitParameter(ParameterSymbol symbol) => new(symbol.Parameter, symbol.Parameter.Name);

    public Declared? VisitLocal(LocalSymbol symbol) => new(symbol.Let.Binding, symbol.Let.Binding.Name);

    public Declared? VisitConst(ConstSymbol symbol) => new(symbol.Const, symbol.Const.Name);

    public Declared? VisitLoopVariable(LoopVariableSymbol symbol) => new(symbol.Variable, symbol.Variable.Name);

    public Declared? VisitBinding(BindingSymbol symbol) => new(symbol.Declaration, symbol.Name);

    public Declared? VisitWitness(WitnessSymbol symbol) => new(symbol.Attribute, symbol.Attribute.Name);

    public Declared? VisitRecord(RecordSymbol symbol) => new(symbol.Record, symbol.Record.Name, symbol.Record.Head);

    public Declared? VisitData(DataSymbol symbol) => new(symbol.Data.Head, symbol.Data.Head.Name, symbol.Data.Head);

    public Declared? VisitVariant(VariantSymbol symbol) => new(symbol.Variant.Head, symbol.Variant.Head.Name);

    public Declared? VisitField(FieldSymbol symbol) => new(symbol.Declaration, symbol.Declaration.Name);

    public Declared? VisitAlias(AliasSymbol symbol) => new(symbol.Alias, symbol.Alias.Name, symbol.Alias.Head);

    public Declared? VisitLeaf(LeafSymbol symbol) => new(symbol.Leaf, symbol.Leaf.Name);

    public Declared? VisitDistinct(DistinctSymbol symbol) => new(symbol.Distinct, symbol.Distinct.Name, symbol.Distinct.Head);

    public Declared? VisitNewtype(NewtypeSymbol symbol) => new(symbol.Newtype.Head, symbol.Newtype.Head.Name, symbol.Newtype.Head);

    public Declared? VisitTrait(TraitSymbol symbol) => new(symbol.Trait.Head, symbol.Trait.Head.Name, symbol.Trait.Head);

    public Declared? VisitTraitField(TraitFieldSymbol symbol) => new(symbol.Field, symbol.Field.Name);

    public Declared? VisitTypeParameter(TypeParameterSymbol symbol) => new(symbol.Declaration, symbol.Name);

    public Declared? VisitEffect(EffectSymbol symbol) => new(symbol.Effect, symbol.Effect.Name);

    public Declared? VisitOperator(OperatorSymbol symbol) => new(symbol.Operator, symbol.Operator.Glyph[0]);

    public Declared? VisitOpenVariant(OpenVariantSymbol symbol) => null;

    public Declared? VisitOpenCase(OpenCaseSymbol symbol) => null;

    public Declared? VisitOpenField(OpenFieldSymbol symbol) => null;

    public Declared? VisitOpenMethod(OpenMethodSymbol symbol) => null;

    public Declared? VisitArithmetic(ArithmeticSymbol symbol) => null;

    public Declared? VisitOpenLiteral(OpenLiteralSymbol symbol) => null;

    public Declared? VisitUnresolved(UnresolvedSymbol symbol) => null;
}

/// <summary>
/// The node that declares a symbol, the token of the name it declares, and the head it writes with its type parameters
/// when it is a record, a data type, an alias, a newtype or a trait; null for any other, which declares none.
/// </summary>
public readonly record struct Declared(HirNode Node, Token Name, HirTypeHead<HirTypeParameter>? Head = null);
