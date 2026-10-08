using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A type with each type parameter in it replaced by the type <paramref name="types"/> holds for it, one per type
/// parameter of its function. A type parameter whose function it does not hold, or which is not pinned yet, stays
/// itself. A type that holds no type parameter is answered as it is. An instance of a generic data type at a type
/// parameter, `Option&lt;T&gt;`, becomes the instance at its replaced arguments, `Option&lt;i64&gt;`, which
/// <see cref="RecordSet.Find(DataType)"/> makes the first time it is named. The element of a type parameter guarded by
/// the bare `List` is the element of the type that one is replaced by.
/// </summary>
public sealed class Substitution(IReadOnlyDictionary<FnDecl, IReadOnlyList<CkType?>> types) : ICkTypeVisitor<CkType>
{
    /// <summary><paramref name="type"/>, written in <paramref name="function"/>, at the type arguments of one call to it.</summary>
    public static CkType Of(CkType type, FnDecl function, IReadOnlyList<CkType?> arguments) =>
        arguments.Count == 0 ? type : type.Accept(new Substitution(new Dictionary<FnDecl, IReadOnlyList<CkType?>> { [function] = arguments }));

    private readonly IReadOnlyDictionary<FnDecl, IReadOnlyList<CkType?>> _types = types;

    /// <summary><paramref name="outer"/>, or no substitution, that also replaces <paramref name="parameter"/> by <paramref name="member"/>.</summary>
    public static Substitution With(Substitution? outer, TypeParameter parameter, CkType member)
    {
        var types = outer is null ? new Dictionary<FnDecl, IReadOnlyList<CkType?>>(ReferenceEqualityComparer.Instance)
            : new Dictionary<FnDecl, IReadOnlyList<CkType?>>(outer._types, ReferenceEqualityComparer.Instance);
        CkType?[] arguments = types.TryGetValue(parameter.Owner, out var held) ? [.. held] : new CkType?[parameter.Owner.TypeParameters.Count];
        arguments[parameter.Index] = member;
        types[parameter.Owner] = arguments;
        return new Substitution(types);
    }

    /// <summary>
    /// The type parameter a call pins through a parameter of <paramref name="declared"/>, or null: `T` itself, the
    /// element of `List&lt;T, N&gt;`, or the first type argument of `Option&lt;T&gt;` that holds one, which
    /// <see cref="Pin"/> reaches. A stored type holds a type parameter nowhere else, so a type it reaches none in holds none.
    /// </summary>
    public static TypeParameter? Reached(CkType declared)
    {
        if (declared is ListType list)
        {
            return Reached(list.Element);
        }

        if (declared is not DataType data)
        {
            return declared as TypeParameter;
        }

        foreach (var argument in data.Arguments)
        {
            if (Reached(argument) is { } reached)
            {
                return reached;
            }
        }

        return null;
    }

    /// <summary>
    /// Pins the type parameter <paramref name="declared"/> reaches, unless it is pinned already, to the part of
    /// <paramref name="actual"/> at its place: `T` to the whole, the element of `List&lt;T, N&gt;` to the element, and each
    /// type argument of `Option&lt;T&gt;` to the argument of an instance of the same data type.
    /// </summary>
    public static void Pin(CkType declared, CkType actual, CkType?[] pinned)
    {
        if (declared is TypeParameter parameter)
        {
            pinned[parameter.Index] ??= actual;
        }
        else if (declared is ListType list && actual is ListType given)
        {
            Pin(list.Element, given.Element, pinned);
        }
        else if (declared is DataType data && actual is DataType instance && instance.Declared == data.Declared)
        {
            foreach (var (argument, at) in data.Arguments.Zip(instance.Arguments))
            {
                Pin(argument, at, pinned);
            }
        }
    }

    /// <summary>
    /// Whether <paramref name="general"/> becomes <paramref name="type"/> once each type parameter it reaches is pinned
    /// from <paramref name="type"/> by <see cref="Pin"/>: `Option&lt;T&gt;` covers every `Option&lt;…&gt;`, and a type that holds
    /// no type parameter covers itself alone.
    /// </summary>
    public static bool Covers(CkType general, CkType type) =>
        Reached(general) is not { } parameter ? general == type : Of(general, parameter.Owner, Pinned(parameter.Owner, general, type)) == type;

    /// <summary>
    /// The type each type parameter of <paramref name="function"/> is pinned to where <paramref name="declared"/>, written
    /// in it, takes <paramref name="actual"/>, or null for one it does not reach.
    /// </summary>
    public static CkType?[] Pinned(FnDecl function, CkType declared, CkType actual)
    {
        var pinned = new CkType?[function.TypeParameters.Count];
        Pin(declared, actual, pinned);
        return pinned;
    }

    public CkType VisitInteger(IntegerType integer) => integer;

    public CkType VisitBool(BoolType truth) => truth;

    public CkType VisitList(ListType list)
    {
        var element = list.Element.Accept(this);
        return element == list.Element ? list : list with { Element = element };
    }

    /// <summary>A variant of `Option&lt;T&gt;` is the variant of the same name of the instance its data type becomes.</summary>
    public CkType VisitRecord(RecordType record) =>
        record.Union is { } union && Reached(union) is not null ? RecordType.Of((DataType)VisitData(union), record.Variant!) : record;

    public CkType VisitData(DataType data) =>
        Reached(data) is null ? data : data with { Arguments = [.. data.Arguments.Select(argument => argument.Accept(this))] };

    public CkType VisitFn(FnType fn) => new FnType([.. fn.Parameters.Select(parameter => parameter.Accept(this))], fn.Result.Accept(this));

    public CkType VisitParameter(TypeParameter parameter) =>
        _types.GetValueOrDefault(parameter.Owner)?[parameter.Index] is not { } type ? parameter
        : parameter.IsElement ? ListType.ElementOf(type) ?? parameter
        : type;
}
