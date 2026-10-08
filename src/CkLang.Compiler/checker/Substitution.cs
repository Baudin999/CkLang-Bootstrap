using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A type with each type parameter in it replaced by the type <paramref name="types"/> holds for it, one per type
/// parameter of its function. A type parameter whose function it does not hold, or which is not pinned yet, stays
/// itself. A type that holds no type parameter is answered as it is. A generic data type is never instantiated at a
/// type parameter, so a data type holds none. The element of a type parameter guarded by the bare `List` is the element
/// of the type that one is replaced by.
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
        CkType?[] arguments = types.TryGetValue(parameter.Owner, out var held) ? [.. held] : new CkType?[parameter.Owner.Signature.Generics!.Parameters.Count];
        arguments[parameter.Index] = member;
        types[parameter.Owner] = arguments;
        return new Substitution(types);
    }

    /// <summary>
    /// The type parameter a call pins through a parameter of <paramref name="declared"/>, or null: `T` itself, or the
    /// element of `List&lt;T, N&gt;`, which <see cref="Pin"/> reaches. A stored type holds a type parameter nowhere else.
    /// </summary>
    public static TypeParameter? Reached(CkType declared) =>
        declared is ListType list ? Reached(list.Element) : declared as TypeParameter;

    /// <summary>
    /// Pins the type parameter <paramref name="declared"/> reaches, unless it is pinned already, to the part of
    /// <paramref name="actual"/> at its place: `T` to the whole, and the element of `List&lt;T, N&gt;` to the element.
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
    }

    public CkType VisitInteger(IntegerType integer) => integer;

    public CkType VisitBool(BoolType truth) => truth;

    public CkType VisitList(ListType list)
    {
        var element = list.Element.Accept(this);
        return element == list.Element ? list : list with { Element = element };
    }

    public CkType VisitRecord(RecordType record) => record;

    public CkType VisitData(DataType data) => data;

    public CkType VisitFn(FnType fn) => new FnType([.. fn.Parameters.Select(parameter => parameter.Accept(this))], fn.Result.Accept(this));

    public CkType VisitParameter(TypeParameter parameter) =>
        _types.GetValueOrDefault(parameter.Owner)?[parameter.Index] is not { } type ? parameter
        : parameter.IsElement ? TypeParameter.ElementOf(type) ?? parameter
        : type;
}
