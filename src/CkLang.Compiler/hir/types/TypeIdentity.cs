namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A concrete type as what it is, never by the alias a source wrote for it, so two equal types print the same: an
/// integer or a float by its Floor leaf, `i64` for `Int`; a list as `List&lt;T, N&gt;`, a string as
/// `List&lt;byte, N&gt;`; a data type or a record at its arguments as they are; a variant under its data type as it
/// is. Bool has no alias.
/// </summary>
public sealed class TypeIdentity : ICkTypeVisitor<CkType>
{
    private static readonly TypeIdentity Instance = new();

    private TypeIdentity()
    {
    }

    /// <summary><paramref name="type"/>, equal to it, with every alias inside it dropped.</summary>
    public static CkType Of(CkType type) => Plain(type);

    /// <summary>A type as what it is: its alias dropped, and the module it was written through, which is no part of it.</summary>
    private static CkType Plain(CkType type) => type.Accept(Instance) with { Through = null };

    public CkType VisitInteger(IntegerType integer) => integer with { Name = integer.Leaf };

    public CkType VisitBool(BoolType truth) => truth with { Name = LanguageNames.Bool };

    public CkType VisitChar(CharType character) => character with { Name = LanguageNames.Char };

    public CkType VisitFloat(FloatType number) => number with { Name = number.Leaf };

    public CkType VisitList(ListType list) => new ListType(Plain(list.Element), list.Capacity is null ? null : Plain(list.Capacity));

    public CkType VisitRecord(RecordType record) =>
        record is { Union: { } union, Variant: { } variant } ? RecordType.Of((DataType)Plain(union), variant)
        : record with { Arguments = [.. record.Arguments.Select(Plain)] };

    public CkType VisitData(DataType data) => data with { Arguments = [.. data.Arguments.Select(Plain)] };

    /// <summary>A distinct type is no alias: its name and its arguments are what it is.</summary>
    public CkType VisitDistinct(DistinctType distinct) => distinct;

    /// <summary>A union is the set of its sides, each as what it is.</summary>
    public CkType VisitUnion(UnionType union) => UnionType.Of(union.Sides.Select(Plain), out _)!;

    public CkType VisitUnit(UnitType unit) => unit;

    public CkType VisitFn(FnType fn) => throw Unspelled(fn);

    public CkType VisitParameter(TypeParameter parameter) => throw Unspelled(parameter);

    public CkType VisitValue(ValueArgument value) => value;

    /// <summary>An instance pins every value parameter of a size expression, which is then the number it reduces to, so none is left.</summary>
    public CkType VisitSize(ComputedSize size) => throw Unspelled(size);

    public CkType VisitError(ErrorType error) => throw Unspelled(error);

    private static InvalidOperationException Unspelled(CkType type) =>
        new($"compiler bug: `{type}` is no concrete type that an instance stands at");
}
