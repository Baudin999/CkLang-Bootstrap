using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A type with each type parameter in it replaced by what <paramref name="meaning"/> answers for it. A type that holds
/// no type parameter is answered as it is. A generic data type is never instantiated at a type parameter, so a data
/// type holds none.
/// </summary>
public sealed class Substitution(Func<TypeParameter, CkType> meaning) : ICkTypeVisitor<CkType>
{
    /// <summary><paramref name="type"/>, written in <paramref name="function"/>, at the type arguments of one call to it.</summary>
    public static CkType Of(CkType type, FnDecl function, IReadOnlyList<CkType> arguments) =>
        arguments.Count == 0 ? type : type.Accept(new Substitution(parameter => parameter.Owner == function ? arguments[parameter.Index] : parameter));

    /// <summary>Every type parameter <paramref name="type"/> holds.</summary>
    public static IReadOnlyList<TypeParameter> Parameters(CkType type)
    {
        var found = new List<TypeParameter>();
        type.Accept(new Substitution(parameter =>
        {
            found.Add(parameter);
            return parameter;
        }));
        return found;
    }

    /// <summary>
    /// Whether a parameter of <paramref name="type"/> pins a type parameter at a call: it takes a value, not a lambda,
    /// and its type holds one.
    /// </summary>
    public static bool Pins(CkType type) => type is not FnType && Parameters(type).Count > 0;

    /// <summary>
    /// Pins each type parameter <paramref name="declared"/> holds, which is not pinned yet, to the part of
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

    public CkType VisitParameter(TypeParameter parameter) => meaning(parameter);
}
