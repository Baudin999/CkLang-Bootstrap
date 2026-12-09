namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// Whether a type carries the capacity of every list inside it, so it can be stored. A record or a data type is
/// sized: each of its fields was resolved as stored where it is declared.
/// </summary>
public sealed class SizedTypes : ICkTypeVisitor<bool>
{
    private static readonly SizedTypes Instance = new();

    public static bool Includes(CkType type) => type.Accept(Instance);

    public bool VisitInteger(IntegerType integer) => true;

    public bool VisitBool(BoolType truth) => true;

    public bool VisitChar(CharType character) => true;

    public bool VisitFloat(FloatType number) => true;

    public bool VisitList(ListType list) => list.Capacity is not null && list.Element.Accept(this);

    public bool VisitRecord(RecordType record) => true;

    public bool VisitData(DataType data) => true;

    /// <summary>A distinct type's representation was resolved as stored where it is declared.</summary>
    public bool VisitDistinct(DistinctType distinct) => true;

    /// <summary>A union is sized when each side is: its tag and room for the largest.</summary>
    public bool VisitUnion(UnionType union) => union.Sides.All(side => side.Accept(this));

    public bool VisitUnit(UnitType unit) => true;

    public bool VisitFn(FnType fn) => true;

    /// <summary>A type parameter stands for the type of a value its call passes, which is stored.</summary>
    public bool VisitParameter(TypeParameter parameter) => true;

    /// <summary>A type parameter with a field set stands for the type of a value its instance makes, which is stored.</summary>
    public bool VisitSet(FieldSetType set) => true;

    /// <summary>A number a type takes stands among its arguments alone, and holds no list.</summary>
    public bool VisitValue(ValueArgument value) => true;

    /// <summary>A size expression a type takes is a number, which holds no list.</summary>
    public bool VisitSize(ComputedSize size) => true;

    /// <summary>A refused type is refused already, so no second refusal names its capacity.</summary>
    public bool VisitError(ErrorType error) => true;
}
