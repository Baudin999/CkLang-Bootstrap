using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// How an impl a newtype inherits from its representation reads at the newtype. A newtype has each impl its
/// representation has of a trait it derives, unless it declares an impl of that trait itself: wherever the
/// representation stands in a type the impl's head or a method's signature names, the newtype stands, so the inherited
/// impl answers in the newtype's name, as `impl Add&lt;i64, i64, i64&gt;` answers `Add&lt;Meters, Meters, Meters&gt;`
/// for `newtype Meters = Int derive(Add)`, and a method that answers `List&lt;i64, size: 2&gt;` answers
/// `List&lt;Meters, size: 2&gt;`. Where the representation stands is read through the newtype's
/// <see cref="DistinctType.Standing"/>, so `Decimal&lt;places: q&gt;` reads as `Price&lt;q&gt;` for `newtype
/// Price&lt;p: Size&gt; = Decimal&lt;places: p&gt;`. A newtype over a newtype may inherit what its representation
/// inherited: each of <see cref="Steps"/> is the instance of one newtype a lookup met, the outermost first, each over
/// the next. <see cref="None"/> takes no step: an impl's own.
/// </summary>
public sealed record Inheritance(IReadOnlyList<DistinctType> Steps)
{
    /// <summary>The reading of an impl at the types it is declared at, which changes no type.</summary>
    public static readonly Inheritance None = new([]);

    /// <summary>
    /// The one step through the first newtype among <paramref name="types"/>, the types a lookup is at, when every place
    /// they hold its representation holds the newtype instead: `Meters` and `Meters` read as `i64` and `i64`, while
    /// `Meters` and `i64` inherit nothing, since a Meters is not an i64. Null where none is a newtype.
    /// </summary>
    public static Inheritance? Over(IReadOnlyList<CkType> types)
    {
        if (types.OfType<DistinctType>().FirstOrDefault() is not { } newtype)
        {
            return null;
        }

        var step = new Inheritance([newtype]);
        foreach (var type in types)
        {
            if (step.Read(step.Down(type)) != type)
            {
                return null;
            }
        }

        return step;
    }

    /// <summary>The newtype of the outermost step, which a lookup met first.</summary>
    public DistinctType Outer => Steps[0];

    /// <summary>These steps over <paramref name="inner"/>, the steps the representation inherited its impl through.</summary>
    public Inheritance Through(Inheritance inner) => new([.. Steps, .. inner.Steps]);

    /// <summary>Each of <paramref name="types"/> as <see cref="Down(CkType)"/> reads it.</summary>
    public IReadOnlyList<CkType> Down(IReadOnlyList<CkType> types) => [.. types.Select(Down)];

    /// <summary>
    /// <paramref name="type"/> at the impl that answers: wherever an instance of a step's newtype stands, its
    /// representation, step by step from the outermost, as `Pair&lt;Meters&gt;` is `Pair&lt;i64&gt;`.
    /// </summary>
    public CkType Down(CkType type)
    {
        var down = type;
        foreach (var step in Steps)
        {
            down = new Rebuilt(step, Up: false).Of(down);
        }

        return down;
    }

    /// <summary>Each of <paramref name="types"/> as <see cref="Read(CkType)"/> reads it.</summary>
    public IReadOnlyList<CkType> Read(IReadOnlyList<CkType> types) => [.. types.Select(Read)];

    /// <summary>
    /// <paramref name="type"/>, a type the impl names at its representation, read at the newtype: each step from the
    /// innermost out sets its newtype wherever its representation stands, as `List&lt;i64, size: 2&gt;` is
    /// `List&lt;Meters, size: 2&gt;`.
    /// </summary>
    public CkType Read(CkType type)
    {
        var read = type;
        for (var at = Steps.Count - 1; at >= 0; at--)
        {
            read = new Rebuilt(Steps[at], Up: true).Of(read);
        }

        return read;
    }

    /// <summary>
    /// The instance of <paramref name="newtype"/>'s declaration whose representation <paramref name="type"/> is: its
    /// standing representation pins each value parameter it holds, and any other takes the number of
    /// <paramref name="newtype"/>, the instance the lookup met. Null where <paramref name="type"/> is no representation of
    /// it.
    /// </summary>
    private static DistinctType? Instance(DistinctType newtype, CkType type)
    {
        var pinned = Substitution.Pinned(newtype.Arguments.Count, newtype.Standing, type);
        IReadOnlyList<CkType> arguments = [.. pinned.Select((argument, place) => argument ?? newtype.Arguments[place])];
        var at = new Substitution(new Dictionary<HirNode, IReadOnlyList<CkType?>> { [newtype.Declaration] = arguments });
        if (newtype.Standing.Accept(at) != type)
        {
            return null;
        }

        return newtype with { Representation = type, Arguments = arguments, Alias = null, Through = null };
    }

    /// <summary>
    /// A type rebuilt part by part with <paramref name="Newtype"/> where its representation stands, when
    /// <paramref name="Up"/>, or else with its representation where it stands: at the type itself, a list's element,
    /// each argument of a record or a data type, each side of a union, and each parameter and the result of a function.
    /// A newtype's arguments are numbers, so another newtype stays as it is.
    /// </summary>
    private sealed record Rebuilt(DistinctType Newtype, bool Up) : ICkTypeVisitor<CkType>
    {
        /// <summary><paramref name="type"/> rebuilt: the step at it where it holds there, or else at each of its parts.</summary>
        public CkType Of(CkType type)
        {
            if (Up && Instance(Newtype, type) is { } instance)
            {
                return instance;
            }

            if (!Up && type is DistinctType distinct && distinct.Declaration == Newtype.Declaration)
            {
                return distinct.Representation;
            }

            return type.Accept(this);
        }

        public CkType VisitInteger(IntegerType integer) => integer;

        public CkType VisitBool(BoolType truth) => truth;

        public CkType VisitChar(CharType character) => character;

        public CkType VisitFloat(FloatType number) => number;

        public CkType VisitList(ListType list)
        {
            var element = Of(list.Element);
            if (element == list.Element)
            {
                return list;
            }

            return new ListType(element, list.Capacity);
        }

        /// <summary>A variant is the variant of the same name of its data type, rebuilt.</summary>
        public CkType VisitRecord(RecordType record)
        {
            if (record.Union is { } union)
            {
                return RecordType.Of((DataType)VisitData(union), record.Declared);
            }

            return record with { Arguments = [.. record.Arguments.Select(Of)] };
        }

        public CkType VisitData(DataType data) => data with { Arguments = [.. data.Arguments.Select(Of)] };

        public CkType VisitDistinct(DistinctType distinct) => distinct;

        public CkType VisitUnion(UnionType union) => UnionType.Of(union.Sides.Select(Of), out _) ?? union;

        public CkType VisitUnit(UnitType unit) => unit;

        public CkType VisitFn(FnType fn) => new FnType([.. fn.Parameters.Select(Of)], Of(fn.Result));

        public CkType VisitParameter(TypeParameter parameter) => parameter;

        public CkType VisitValue(ValueArgument value) => value;

        public CkType VisitSize(ComputedSize size) => size;

        public CkType VisitSet(FieldSetType set) => set;

        public CkType VisitError(ErrorType error) => error;
    }
}
