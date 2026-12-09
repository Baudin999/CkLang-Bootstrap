namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A type as what it is, never by the alias a source wrote for it or the module it named it through, so two equal types
/// print the same: an integer or a float by its Floor leaf, `i64` for `Int`; a list as `List&lt;T, size: N&gt;`, a
/// string as `List&lt;byte, size: N&gt;`; a data type or a record at its arguments as they are; a variant under its
/// data type as it is. A type parameter, a value parameter and a size expression are what they are already.
/// </summary>
public sealed class TypeIdentity : ICkTypeVisitor<CkType>
{
    private static readonly TypeIdentity Instance = new();

    private TypeIdentity()
    {
    }

    /// <summary><paramref name="type"/>, equal to it, with every alias inside it dropped.</summary>
    public static CkType Of(CkType type) => type.Accept(Instance) with { Through = null, Alias = null };

    public CkType VisitInteger(IntegerType integer) => integer;

    public CkType VisitBool(BoolType truth) => truth;

    public CkType VisitChar(CharType character) => character;

    public CkType VisitFloat(FloatType number) => number;

    public CkType VisitList(ListType list) => new ListType(Of(list.Element), list.Capacity is null ? null : Of(list.Capacity));

    public CkType VisitRecord(RecordType record) =>
        record.Union is { } union ? RecordType.Of((DataType)Of(union), record.Declared)
        : record with { Arguments = [.. record.Arguments.Select(Of)] };

    public CkType VisitData(DataType data) => data with { Arguments = [.. data.Arguments.Select(Of)] };

    /// <summary>A distinct type is no alias: its name and its arguments are what it is.</summary>
    public CkType VisitDistinct(DistinctType distinct) => distinct;

    /// <summary>A union is the set of its sides, each as what it is.</summary>
    public CkType VisitUnion(UnionType union) => UnionType.Of(union.Sides.Select(Of), out _)!;

    public CkType VisitUnit(UnitType unit) => unit;

    public CkType VisitFn(FnType fn) => new FnType([.. fn.Parameters.Select(Of)], Of(fn.Result));

    public CkType VisitParameter(TypeParameter parameter) => parameter;

    public CkType VisitSet(FieldSetType set) => set with { Base = Of(set.Base), Value = Of(set.Value) };

    public CkType VisitValue(ValueArgument value) => value;

    public CkType VisitSize(ComputedSize size) => size;

    public CkType VisitError(ErrorType error) => error;
}
