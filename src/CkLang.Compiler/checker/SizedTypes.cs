namespace CkLang.Compiler.Checker;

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

    public bool VisitList(ListType list) => list.Capacity is not null && list.Element.Accept(this);

    public bool VisitRecord(RecordType record) => true;

    public bool VisitData(DataType data) => true;

    public bool VisitFn(FnType fn) => true;
}
