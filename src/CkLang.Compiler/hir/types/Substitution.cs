using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A type with each type parameter in it replaced by the type <paramref name="types"/> holds for it, one per type
/// parameter of its function. A type parameter whose function it does not hold, or which is not pinned yet, stays
/// itself. A type that holds no type parameter is answered as it is. An instance of a generic record or data type at a
/// type parameter, `Option&lt;T&gt;`, becomes the instance at its replaced arguments, `Option&lt;i64&gt;`, which the
/// checker makes the first time it is named. A list at a value parameter, `List&lt;U, size: n&gt;`, becomes the list at
/// the number n is replaced by, which prints as a list: an alias's name at a value parameter, as `String&lt;size:
/// n&gt;`, names no instance.
/// </summary>
public sealed class Substitution(IReadOnlyDictionary<HirNode, IReadOnlyList<CkType?>> types) : ICkTypeVisitor<CkType>
{
    /// <summary>
    /// <paramref name="type"/>, written in <paramref name="function"/>, at the type arguments of one call to it, one per
    /// place, which each owner of the type parameters it takes reads.
    /// </summary>
    public static CkType Of(CkType type, HirFn function, IReadOnlyList<CkType?> arguments)
    {
        if (arguments.Count == 0)
        {
            return type;
        }

        if (!Holds(type))
        {
            return type;
        }

        return type.Accept(At(function, arguments));
    }

    /// <summary>The substitution of the type parameters of <paramref name="function"/> by <paramref name="arguments"/>, one per place.</summary>
    public static Substitution At(HirFn function, IReadOnlyList<CkType?> arguments) =>
        new(function.TypeOwners.ToDictionary(owner => owner, _ => arguments));

    private readonly IReadOnlyDictionary<HirNode, IReadOnlyList<CkType?>> _types = types;

    /// <summary><paramref name="outer"/>, or no substitution, that also replaces <paramref name="parameter"/> by <paramref name="member"/>.</summary>
    public static Substitution With(Substitution? outer, TypeParameter parameter, CkType member)
    {
        var types = outer is null ? new Dictionary<HirNode, IReadOnlyList<CkType?>>(ReferenceEqualityComparer.Instance)
            : new Dictionary<HirNode, IReadOnlyList<CkType?>>(outer._types, ReferenceEqualityComparer.Instance);
        CkType?[] arguments = types.TryGetValue(parameter.Owner, out var held) ? [.. held] : new CkType?[parameter.Arity];
        arguments[parameter.Index] = member;
        types[parameter.Owner] = arguments;
        return new Substitution(types);
    }

    /// <summary>The first type parameter of <see cref="Pinning"/>, or null when a call pins none through <paramref name="declared"/>.</summary>
    public static TypeParameter? Reached(CkType declared) => Pinning(declared).FirstOrDefault();

    /// <summary>
    /// Each type parameter a call pins through a parameter of <paramref name="declared"/> by the value's own type: each
    /// of <see cref="Reaching"/> outside a function type, so `Pair&lt;A, B&gt;` pins both, and those of the one side of
    /// a union that holds any, as `T` of `T or NoPath`. A function type pins its type parameters only once the others
    /// give a lambda its parameters' types, so `Fn(T) -&gt; U` is none of these.
    /// </summary>
    public static IEnumerable<TypeParameter> Pinning(CkType declared)
    {
        if (declared is UnionType union)
        {
            return Open(union) is { } side ? Pinning(side) : [];
        }

        var shape = declared.Accept(Shapes.Instance);
        if (shape.Parameter is { } parameter)
        {
            return [parameter];
        }

        if (!shape.Typed)
        {
            return [];
        }

        return shape.Parts.SelectMany(Pinning);
    }

    /// <summary>
    /// The one side of <paramref name="union"/> that holds a type parameter, which a value passed pins with what it holds
    /// beyond the other sides, as `T` of `T or NoPath`; null when no side holds one or more than one does, as `A or B`,
    /// where nothing says which side a value is.
    /// </summary>
    public static CkType? Open(UnionType union)
    {
        var open = union.Sides.Where(Holds).ToList();
        if (open is [var side])
        {
            return side;
        }

        return null;
    }

    /// <summary>
    /// Each type parameter <paramref name="type"/> holds, in the order <see cref="Pin"/> reaches them: `T` itself, the
    /// element and the capacity of `List&lt;T, size: n&gt;`, each type argument of `Option&lt;T&gt;`, of `Pair&lt;T,
    /// U&gt;` and of the data type of a variant, and each parameter and the result of `Fn(T) -&gt; U`. A type it
    /// reaches none in holds none.
    /// </summary>
    public static IEnumerable<TypeParameter> Reaching(CkType type)
    {
        var shape = type.Accept(Shapes.Instance);
        return shape.Parameter is { } parameter ? [parameter] : shape.Parts.SelectMany(Reaching);
    }

    /// <summary>Each size expression <paramref name="type"/> takes anywhere, as `a + b` of `List&lt;Decimal&lt;places: a + b&gt;, size: 3&gt;`.</summary>
    public static IEnumerable<ComputedSize> Computed(CkType type)
    {
        if (type is ComputedSize expression)
        {
            return [expression];
        }

        return type.Accept(Shapes.Instance).Parts.SelectMany(Computed);
    }

    /// <summary>
    /// The type parameters a call pins through <paramref name="declared"/>, the types of a function's parameters: each
    /// of <see cref="Pinning"/>. A size expression pins none: a pattern solves no equation, so a value parameter a size
    /// expression alone names is one a call cannot pin.
    /// </summary>
    public static HashSet<TypeParameter> Pinned(IReadOnlyList<CkType> declared) => declared.SelectMany(Pinning).ToHashSet();

    /// <summary>
    /// Whether <paramref name="inner"/> lies within <paramref name="outer"/>: <paramref name="outer"/> is
    /// <paramref name="inner"/> with parts built around it or inside its parts, as `i64` lies within
    /// `Option&lt;i64&gt;` and `Pair&lt;i64, Bool&gt;` within `Pair&lt;List&lt;i64, size: 2&gt;,
    /// Option&lt;Bool&gt;&gt;`. A number lies within every number of its sign as far from 0 or further, and a variant
    /// within itself alone. Of every endless sequence of types, some type lies within a later one, so a sequence in
    /// which none does ends.
    /// </summary>
    public static bool Within(CkType inner, CkType outer)
    {
        if (Couples(inner, outer))
        {
            return true;
        }

        foreach (var part in outer.Accept(Shapes.Instance).Parts)
        {
            if (Within(inner, part))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>
    /// Whether <paramref name="inner"/> lies within <paramref name="outer"/> part by part: both are of one kind, and each
    /// part of the first lies within the part of the second at its place.
    /// </summary>
    private static bool Couples(CkType inner, CkType outer)
    {
        if (inner is ValueArgument near && outer is ValueArgument far)
        {
            return ValueWithin(near, far);
        }

        var shape = inner.Accept(Shapes.Instance);
        var around = outer.Accept(Shapes.Instance);
        if (!Equals(shape.Kind, around.Kind) || shape.Parts.Count != around.Parts.Count)
        {
            return false;
        }

        for (var index = 0; index < shape.Parts.Count; index++)
        {
            if (!Within(shape.Parts[index], around.Parts[index]))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// Whether <paramref name="near"/> lies within <paramref name="far"/>: a number no farther from zero on its side, and
    /// a variant only itself.
    /// </summary>
    private static bool ValueWithin(ValueArgument near, ValueArgument far)
    {
        if (near.Number is not { } inner || far.Number is not { } outer)
        {
            return near == far;
        }

        if (Int128.Sign(inner) != Int128.Sign(outer))
        {
            return false;
        }

        return Int128.Abs(inner) <= Int128.Abs(outer);
    }

    /// <summary>Whether <paramref name="type"/> holds a type parameter anywhere.</summary>
    public static bool Holds(CkType type)
    {
        var shape = type.Accept(Shapes.Instance);
        if (shape.Parameter is not null)
        {
            return true;
        }

        foreach (var part in shape.Parts)
        {
            if (Holds(part))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>
    /// <paramref name="type"/> as a type parameter is pinned to it: by what it is, `i64` for `Int`, unless it holds a
    /// type parameter, which has no identity yet.
    /// </summary>
    public static CkType Spelled(CkType type) => Holds(type) ? type : TypeIdentity.Of(type);

    /// <summary>
    /// Pins each type parameter <paramref name="declared"/> reaches, unless it is pinned already, to the part of
    /// <paramref name="actual"/> at its place: `T` to the whole, and each part of a type, as the element and the
    /// capacity of `List&lt;T, size: n&gt;`, to the part of a type of the same kind, as each parameter and the result of
    /// `Fn(T) -&gt; U`. The one side of a union that holds a type parameter is pinned as <see cref="Side"/> says. A size
    /// expression pins nothing: a pattern solves no equation, so `n` of `n + 3` is pinned elsewhere or not at all. A
    /// type that holds no type parameter is pinned by what it is, `i64` for `Int`, so everything that takes its type
    /// from the pin, an instance's slot and a lambda's parameter, spells it so.
    /// </summary>
    public static void Pin(CkType declared, CkType actual, CkType?[] pinned)
    {
        if (declared is UnionType union)
        {
            Side(union, actual, pinned);
            return;
        }

        if (declared is ComputedSize)
        {
            return;
        }

        var shape = declared.Accept(Shapes.Instance);
        if (shape.Parameter is { } parameter)
        {
            pinned[parameter.Index] ??= Spelled(actual);
            return;
        }

        var given = actual.Accept(Shapes.Instance);
        if (Equals(shape.Kind, given.Kind) && shape.Parts.Count == given.Parts.Count)
        {
            foreach (var (part, at) in shape.Parts.Zip(given.Parts))
            {
                Pin(part, at, pinned);
            }
        }
    }

    /// <summary>
    /// Pins the one side of <paramref name="union"/> that holds a type parameter, <see cref="Open"/>, to what
    /// <paramref name="actual"/> holds beyond the other sides: `T` of `T or NoPath` to `Int` where an `Int` is passed, and
    /// where an `Int or NoPath` is. A value that is one of the other sides, as a `NoPath`, pins nothing; one that holds
    /// several sides beyond them pins the side to their union.
    /// </summary>
    private static void Side(UnionType union, CkType actual, CkType?[] pinned)
    {
        if (Open(union) is not { } open)
        {
            return;
        }

        IReadOnlyList<CkType> given = [actual];
        if (actual is UnionType sides)
        {
            given = sides.Sides;
        }

        var beyond = given.Where(side => !union.Sides.Contains(side)).ToList();
        if (beyond is [var only])
        {
            Pin(open, only, pinned);
            return;
        }

        if (beyond.Count > 1)
        {
            Pin(open, UnionType.Of(beyond, out _)!, pinned);
        }
    }

    /// <summary>
    /// Pins each type parameter the declared type of each of <paramref name="pairs"/> reaches, as
    /// <see cref="Pin(CkType, CkType, CkType?[])"/> does.
    /// </summary>
    public static void Pin(IReadOnlyList<(CkType Declared, CkType Actual)> pairs, CkType?[] pinned)
    {
        foreach (var (declared, actual) in pairs)
        {
            Pin(declared, actual, pinned);
        }
    }

    /// <summary>
    /// The type each first type of <paramref name="pairs"/> becomes under the one substitution of the type parameters
    /// both sides reach that makes each pair one type, or null when none does: `Pair&lt;T, i64&gt;` and `Pair&lt;i64,
    /// U&gt;` are both `Pair&lt;i64, i64&gt;`. A type parameter reached anywhere in the pairs is one type. A size
    /// expression binds nothing and never makes two types differ: once the rest is bound, it and its pair are one when
    /// both settle to one polynomial, and one with a value parameter still free may be any number, so it is one with
    /// its pair: `Decimal&lt;places: a + b&gt;` is `Decimal&lt;places: 9&gt;` where a is 7 and b is 2. A union is a
    /// set, whose sides pair with no place, so it binds nothing either and settles as a size expression does.
    /// </summary>
    public static IReadOnlyList<CkType>? Unified(IReadOnlyList<(CkType First, CkType Second)> pairs)
    {
        var bound = new Dictionary<TypeParameter, CkType>();
        var computed = new List<(CkType Size, CkType Pair)>();
        if (!pairs.All(pair => Unify(pair.First, pair.Second, bound, computed)))
        {
            return null;
        }

        Substitution? substitution = null;
        foreach (var (parameter, type) in bound)
        {
            substitution = With(substitution, parameter, type);
        }

        var settled = computed.Select(pair => (Size: Settled(pair.Size, substitution), Pair: Settled(pair.Pair, substitution)));
        return settled.All(pair => pair.Size == pair.Pair || Holds(pair.Size) || Holds(pair.Pair))
            ? [.. pairs.Select(pair => Settled(pair.First, substitution))]
            : null;
    }

    /// <summary>
    /// Whether one substitution, extending <paramref name="bound"/>, makes <paramref name="first"/> and
    /// <paramref name="second"/> one type, each pair whose side is a size expression or a union left in <paramref name="computed"/>
    /// to settle once every other pair is bound.
    /// </summary>
    private static bool Unify(CkType first, CkType second, Dictionary<TypeParameter, CkType> bound, List<(CkType Size, CkType Pair)> computed)
    {
        var (one, other) = (Bound(first, bound), Bound(second, bound));
        var (shape, given) = (one.Accept(Shapes.Instance), other.Accept(Shapes.Instance));
        if (shape.Parameter is { } parameter)
        {
            return Bind(parameter, other, bound);
        }

        if (given.Parameter is { } at)
        {
            return Bind(at, one, bound);
        }

        if (one is ComputedSize or UnionType || other is ComputedSize or UnionType)
        {
            computed.Add((one, other));
            return true;
        }

        return Equals(shape.Kind, given.Kind) && shape.Parts.Count == given.Parts.Count
            && shape.Parts.Zip(given.Parts).All(pair => Unify(pair.First, pair.Second, bound, computed));
    }

    /// <summary>Binds <paramref name="parameter"/>, which <paramref name="bound"/> leaves free, to <paramref name="type"/>, unless the type holds it.</summary>
    private static bool Bind(TypeParameter parameter, CkType type, Dictionary<TypeParameter, CkType> bound) =>
        type == parameter || (!Occurs(parameter, type, bound) && bound.TryAdd(parameter, type));

    /// <summary>Whether <paramref name="type"/> holds <paramref name="parameter"/>, itself or through a type parameter <paramref name="bound"/> binds.</summary>
    private static bool Occurs(TypeParameter parameter, CkType type, Dictionary<TypeParameter, CkType> bound) =>
        Reaching(type).Any(reached => reached == parameter || (bound.TryGetValue(reached, out var held) && Occurs(parameter, held, bound)));

    /// <summary><paramref name="type"/>, or when it is a type parameter <paramref name="bound"/> binds, the type that is bound to.</summary>
    private static CkType Bound(CkType type, Dictionary<TypeParameter, CkType> bound) =>
        type.Accept(Shapes.Instance).Parameter is { } parameter && bound.TryGetValue(parameter, out var held) ? Bound(held, bound) : type;

    /// <summary><paramref name="type"/> under <paramref name="substitution"/>, again until it no longer changes.</summary>
    private static CkType Settled(CkType type, Substitution? substitution)
    {
        if (substitution is null)
        {
            return type;
        }

        for (var next = type.Accept(substitution); next != type; next = type.Accept(substitution))
        {
            type = next;
        }

        return type;
    }

    /// <summary>
    /// Whether each general type of <paramref name="pairs"/>, written in one function or impl, becomes its type once the
    /// type parameters they reach are pinned across all of them: `Pair&lt;T, T&gt;` covers `Pair&lt;i64, i64&gt;`, not
    /// `Pair&lt;i64, i32&gt;`. A method of an impl reaches the impl's type parameters and its own, each at its place.
    /// <paramref name="admits"/>, when given, holds each type parameter's guard to the type it is pinned to.
    /// </summary>
    public static bool Covers(IReadOnlyList<(CkType General, CkType Type)> pairs, Func<TypeParameter, CkType, bool>? admits = null)
    {
        var reached = pairs.SelectMany(pair => Reaching(pair.General)).ToList();
        if (reached.Count == 0)
        {
            return pairs.All(pair => pair.General == pair.Type);
        }

        var pinned = new CkType?[reached.Max(parameter => parameter.Arity)];
        Pin(pairs, pinned);
        var substitution = new Substitution(reached.Select(parameter => parameter.Owner).Distinct()
            .ToDictionary(owner => owner, IReadOnlyList<CkType?> (_) => pinned));
        return pairs.All(pair => pair.General.Accept(substitution) == pair.Type)
            && reached.All(parameter => admits is null || pinned[parameter.Index] is not { } type || admits(parameter, type));
    }

    /// <summary>
    /// The type each of the <paramref name="arity"/> type parameters of a function is pinned to where
    /// <paramref name="declared"/>, written in it, takes <paramref name="actual"/>, or null for one it does not reach.
    /// </summary>
    public static CkType?[] Pinned(int arity, CkType declared, CkType actual)
    {
        var pinned = new CkType?[arity];
        Pin(declared, actual, pinned);
        return pinned;
    }

    public CkType VisitInteger(IntegerType integer) => integer;

    public CkType VisitBool(BoolType truth) => truth;

    public CkType VisitChar(CharType character) => character;

    public CkType VisitFloat(FloatType number) => number;

    public CkType VisitList(ListType list)
    {
        var (element, capacity) = (list.Element.Accept(this), list.Capacity?.Accept(this));
        return element == list.Element && capacity == list.Capacity ? list
            : capacity == list.Capacity ? list with { Element = element }
            : new ListType(element, capacity);
    }

    /// <summary>
    /// `Pair&lt;T, U&gt;` is the instance at its replaced arguments, and a variant of `Option&lt;T&gt;` the variant of the
    /// same name of the instance its data type becomes.
    /// </summary>
    public CkType VisitRecord(RecordType record) =>
        !Holds(record) ? record
        : record.Union is { } union ? RecordType.Of((DataType)VisitData(union), record.Declared)
        : record with { Arguments = [.. record.Arguments.Select(argument => argument.Accept(this))] };

    public CkType VisitData(DataType data) =>
        !Holds(data) ? data : data with { Arguments = [.. data.Arguments.Select(argument => argument.Accept(this))] };

    /// <summary>
    /// `Name&lt;n&gt;` of `newtype Name&lt;n: Size&gt; = String&lt;size: n&gt;` is the distinct type at its replaced
    /// arguments, over its representation at them: the representation names what the arguments stand for, so
    /// `Name&lt;3&gt;` is over `String&lt;size: 3&gt;`.
    /// </summary>
    public CkType VisitDistinct(DistinctType distinct)
    {
        if (!Holds(distinct))
        {
            return distinct;
        }

        var representation = distinct.Representation.Accept(this);
        IReadOnlyList<CkType> arguments = [.. distinct.Arguments.Select(argument => argument.Accept(this))];
        return distinct with { Representation = representation, Arguments = arguments };
    }

    /// <summary>
    /// `T or NoPath` is the union of its sides, each replaced, a union a side becomes flattened into its own, as
    /// `Int or Bool or NoPath` where T is `Int or Bool`. An instance whose sides become one type is refused where the
    /// checker makes it, before any substitution reaches it, so meeting one here is a compiler bug: a union is never
    /// collapsed into fewer sides.
    /// </summary>
    public CkType VisitUnion(UnionType union)
    {
        if (!Holds(union))
        {
            return union;
        }

        var sides = union.Sides.Select(side => side.Accept(this));
        if (UnionType.Of(sides, out var twice) is not { } replaced)
        {
            throw new InvalidOperationException(
                $"compiler bug: `{union}` names `{twice}` twice at an instance, and no refusal caught the instance before it was substituted");
        }

        return replaced;
    }

    public CkType VisitUnit(UnitType unit) => unit;

    public CkType VisitFn(FnType fn) => new FnType([.. fn.Parameters.Select(parameter => parameter.Accept(this))], fn.Result.Accept(this));

    public CkType VisitParameter(TypeParameter parameter) => _types.GetValueOrDefault(parameter.Owner)?[parameter.Index] ?? parameter;

    public CkType VisitValue(ValueArgument value) => value;

    /// <summary>
    /// A size expression computes over what each value parameter is replaced by, so one whose every value parameter is
    /// pinned is the number it reduces to.
    /// </summary>
    public CkType VisitSize(ComputedSize size) => size.Over(VisitParameter);

    public CkType VisitError(ErrorType error) => error;

    /// <summary>
    /// A type parameter with a field set is the type its impl names once the base is replaced by a type, as
    /// `C&lt;size: n&gt;` is `List&lt;Int, size: 2&gt;` where C is `List&lt;Int, size: 8&gt;` and n is 2.
    /// </summary>
    public CkType VisitSet(FieldSetType set) => set.At(set.Base.Accept(this), set.Value.Accept(this));

    /// <summary>
    /// What a type is made of: the type parameter it is, or its kind and its parts, each of which may hold a type
    /// parameter, and whether a value of it is typed by itself, so a call pins through its parts.
    /// </summary>
    private readonly record struct Shape(TypeParameter? Parameter, object? Kind, IReadOnlyList<CkType> Parts, bool Typed = true);

    /// <summary>The <see cref="Shape"/> of each kind of type.</summary>
    private sealed class Shapes : ICkTypeVisitor<Shape>
    {
        public static readonly Shapes Instance = new();

        public Shape VisitInteger(IntegerType integer) => new(null, integer, []);

        public Shape VisitBool(BoolType truth) => new(null, truth, []);

        public Shape VisitChar(CharType character) => new(null, character, []);

        public Shape VisitFloat(FloatType number) => new(null, number, []);

        /// <summary>
        /// A list is its element and its capacity, a number a type takes, as `places` of `Decimal&lt;places:
        /// places&gt;` is.
        /// </summary>
        public Shape VisitList(ListType list) => new(null, ListType.ListName, list.Capacity is { } capacity ? [list.Element, capacity] : [list.Element]);

        /// <summary>A record is its declaration's, at its arguments; a variant is its data type's, at the same arguments.</summary>
        public Shape VisitRecord(RecordType record) =>
            record.Union is { } union ? new(null, (union.Declared, record.Declared), union.Arguments)
            : new(null, record.Declared, record.Arguments);

        public Shape VisitData(DataType data) => new(null, data.Declared, data.Arguments);

        /// <summary>
        /// A distinct type is its declaration's, at its arguments. Its representation is what its arguments make of it,
        /// so it is no part: `Name&lt;n&gt;` over `String&lt;size: n&gt;` pins n against `Name&lt;3&gt;` over
        /// `String&lt;size: 3&gt;`.
        /// </summary>
        public Shape VisitDistinct(DistinctType distinct) => new(null, distinct.Name, distinct.Arguments);

        /// <summary>
        /// A union is its sides, each of which may hold a type parameter. It is a set, so a call pins nothing through it,
        /// and two unions are of one kind when they have as many sides.
        /// </summary>
        public Shape VisitUnion(UnionType union) => new(null, (nameof(UnionType), union.Sides.Count), union.Sides, Typed: false);

        public Shape VisitUnit(UnitType unit) => new(null, unit, []);

        /// <summary>A function value is typed by the parameter it is passed to, never by itself.</summary>
        public Shape VisitFn(FnType fn) => new(null, (nameof(FnType), fn.Parameters.Count), [.. fn.Parameters, fn.Result], Typed: false);

        public Shape VisitParameter(TypeParameter parameter) => new(parameter, null, []);

        /// <summary>A number a type takes is its kind: two match when their numbers are equal.</summary>
        public Shape VisitValue(ValueArgument value) => new(null, value, []);

        /// <summary>
        /// A size expression reaches its value parameters and is computed from them, so a call pins none of them through
        /// it; what it is one with, <see cref="Unified"/> settles once the rest is bound.
        /// </summary>
        public Shape VisitSize(ComputedSize size) => new(null, (nameof(ComputedSize), size.Value, size.Kind), size.Parameters, Typed: false);

        public Shape VisitError(ErrorType error) => new(null, error, []);

        /// <summary>
        /// A type parameter with a field set is its base and its value, which may each hold a type parameter. What it is
        /// depends on the impl its base takes, so a call pins nothing through it.
        /// </summary>
        public Shape VisitSet(FieldSetType set) => new(null, (nameof(FieldSetType), set.Trait, set.Field), [set.Base, set.Value], Typed: false);
    }
}
