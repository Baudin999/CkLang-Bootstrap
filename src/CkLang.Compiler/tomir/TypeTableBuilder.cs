using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Builds the one <see cref="TypeTable"/> of a program from the concrete types the checker settled: each type takes the
/// next id the first time it is met, after the types it holds, and keeps it. Two checker types take one id exactly when
/// they are equal, so an alias takes its type's, `Int` the id of `i64`, and each type prints the name it was first met
/// by. A record's fields and a data type's variants are read from <paramref name="records"/>.
/// </summary>
public sealed class TypeTableBuilder(RecordSet records) : ICkTypeVisitor<ConcreteType>
{
    private readonly Dictionary<CkType, TypeId> _ids = [];
    private readonly Dictionary<TypeId, CkType> _written = [];
    private readonly List<ConcreteType> _types = [];
    private readonly List<(IReadOnlyList<TypeId> Captures, TypeId Id)> _closures = [];
    private TypeId? _address;

    /// <summary>The table of every type met so far.</summary>
    public TypeTable Table => new([.. _types]);

    /// <summary>
    /// The id of the address type, which no type of the checker names, so it takes the next id the first time it is
    /// asked for.
    /// </summary>
    public TypeId Address => _address ??= Added(new ConcreteAddress());

    /// <summary>
    /// The id of the closure type of a function value that carries <paramref name="captures"/>, in order; two closures
    /// that carry the same take one id, the next one the first time it is asked for.
    /// </summary>
    public TypeId Closure(IReadOnlyList<TypeId> captures)
    {
        foreach (var (known, id) in _closures)
        {
            if (known.SequenceEqual(captures))
            {
                return id;
            }
        }

        var added = Added(new ConcreteClosure(captures));
        _closures.Add((captures, added));
        return added;
    }

    /// <summary>
    /// Gives the case of a frame <paramref name="id"/> names, a record its source declares without fields, the fields
    /// <paramref name="point"/> lays out: the locals a function keeps across an await point, which only the MIR knows.
    /// </summary>
    public void Define(TypeId id, ConcreteRecord point) => _types[id.Index] = point;

    /// <summary>The type of the checker <paramref name="id"/> was given out for, the first that took it; null for the address type and a closure.</summary>
    public CkType? Written(TypeId id) => _written.GetValueOrDefault(id);

    /// <summary>The type <paramref name="id"/> names, which this gave out.</summary>
    public ConcreteType this[TypeId id] => _types[id.Index];

    /// <summary>
    /// The id of <paramref name="type"/>, which must be concrete: a type parameter is replaced before it is met. The
    /// checker refuses a type that holds itself, so the walk into the types it holds ends.
    /// </summary>
    public TypeId Of(CkType type)
    {
        if (_ids.TryGetValue(type, out var id))
        {
            return id;
        }

        id = Added(type.Accept(this));
        _ids[type] = id;
        _written[id] = type;
        return id;
    }

    private TypeId Added(ConcreteType described)
    {
        _types.Add(described);
        return new TypeId(_types.Count - 1);
    }

    public ConcreteType VisitInteger(IntegerType integer) => new ConcreteInteger(integer.ToString(), integer.Format);

    public ConcreteType VisitBool(BoolType truth) => new ConcreteBool(truth.ToString(), truth.Integer.Format);

    public ConcreteType VisitChar(CharType character) => new ConcreteInteger(character.ToString(), character.Integer.Format, CharType.LastScalar);

    public ConcreteType VisitFloat(FloatType number) => new ConcreteFloat(number.ToString(), number.Format);

    public ConcreteType VisitList(ListType list) => new ConcreteList(list.ToString(), Of(list.Element), list.StoredCapacity);

    public ConcreteType VisitRecord(RecordType record)
    {
        var fields = records.Find(record).Fields;
        return new ConcreteRecord(record.ToString(), [.. fields.Select(field => Of(field.Type))], [.. fields.Select(field => field.Name)]);
    }

    public ConcreteType VisitData(DataType data) =>
        new ConcreteData(data.ToString(), [.. records.Find(data).Variants.Select(variant => Of(variant.Type))]);

    /// <summary>A union holds one of its sides as a data value holds one of its variants: its cases are its sides in the order of their tags.</summary>
    public ConcreteType VisitUnion(UnionType union) => new ConcreteData(union.ToString(), [.. union.Cases.Select(Of)]);

    /// <summary>Unit takes no byte: a record of no fields.</summary>
    public ConcreteType VisitUnit(UnitType unit) => new ConcreteRecord(unit.ToString(), [], []);

    /// <summary>
    /// A distinct type is its representation under its own name: the same layout and values, and an id of its own, so
    /// a frame names it as the source writes it.
    /// </summary>
    public ConcreteType VisitDistinct(DistinctType distinct) => distinct.Representation.Accept(this) with { Name = distinct.ToString() };

    /// <summary>A function value's type is what it carries, which <see cref="Closure"/> names: its signature takes no id.</summary>
    public ConcreteType VisitFn(FnType fn) => throw new InvalidOperationException($"compiler bug: `{fn}` took an id by its signature, where a closure takes one by what it carries");

    public ConcreteType VisitParameter(TypeParameter parameter) =>
        throw new InvalidOperationException($"compiler bug: `{parameter}` is a type parameter of `{parameter.OwnerName}`, which lowering replaces before it is met");

    public ConcreteType VisitSet(FieldSetType set) =>
        throw new InvalidOperationException($"compiler bug: `{set}` sets a field of a type parameter, which lowering replaces before it is met");

    public ConcreteType VisitSize(ComputedSize size) =>
        throw new InvalidOperationException($"compiler bug: the size {size}, which a type takes, reached the type table as a type of its own");

    public ConcreteType VisitValue(ValueArgument value) =>
        throw new InvalidOperationException($"compiler bug: the value {value}, which a type takes, reached the type table as a type of its own");

    public ConcreteType VisitError(ErrorType error) => throw new InvalidOperationException("compiler bug: a refused program reached the type table");
}
