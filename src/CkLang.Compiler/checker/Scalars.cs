namespace CkLang.Compiler.Checker;

/// <summary>Whether a value of a type is one scalar, which a word holds: an integer or Bool. Any other value is copied.</summary>
public sealed class Scalars : ICkTypeVisitor<bool>
{
    private static readonly Scalars Instance = new();

    public static bool Includes(CkType type) => type.Accept(Instance);

    public bool VisitInteger(IntegerType integer) => true;

    public bool VisitBool(BoolType truth) => true;

    public bool VisitList(ListType list) => false;

    public bool VisitRecord(RecordType record) => false;

    public bool VisitData(DataType data) => false;

    public bool VisitFn(FnType fn) => false;
}
