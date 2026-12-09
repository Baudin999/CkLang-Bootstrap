using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Types `Floor::leaf&lt;T&gt;(a, b)`, the last word of a stdlib method's body: the call of a leaf the compiler lowers
/// to one machine operation, or a leaf of every list, `Floor::slots&lt;T, n&gt;(c)`, which works on the list where it
/// lies. Floor.ckh declares the leaf: its type parameters, each with the floor types its guard lists, its parameters
/// and its result, which the call is held to, and a leaf that writes its list where it lies takes it as a mut parameter,
/// which the call lends. The call reaches no function: it is the leaf, in place.
/// </summary>
public sealed class FloorCalls(TypeResolver resolver, CheckedProgram program, Lending lending, Func<TypeResolver> written, Action<HirExpression, CkType> expect,
    ErrorSink sink)
{
    /// <summary>The leaf segment of <paramref name="call"/>, a call of `Floor::leaf&lt;T&gt;(…)`, or null for any other call.</summary>
    public static HirPathSegment? Reaches(HirCall call) =>
        call.Callee is HirPath { Segments: [{ Name: var floor, Arguments: null }, { Arguments: not null } leaf] } && floor.Is(Syntax.FloorModule) ? leaf : null;

    /// <summary>Checks <paramref name="call"/>, which reaches <paramref name="leaf"/>, against Floor.ckh's declaration of it, and answers the leaf it is.</summary>
    public ResolvedOperator Check(HirCall call, HirPathSegment leaf)
    {
        var floor = FloorLeaves.Named(leaf.Name.Text);
        var (types, result) = Declared(call, leaf);
        return new ResolvedOperator(floor, types[0], result, call.Arguments);
    }

    /// <summary>
    /// Checks <paramref name="call"/>, which reaches <paramref name="leaf"/>, the leaf <paramref name="method"/> of every
    /// list, against Floor.ckh's declaration of it, and answers the call of it on the list it is given, and its result.
    /// </summary>
    public (ListCall Listed, CkType Result) Check(HirCall call, HirPathSegment leaf, ListMethod method)
    {
        var (_, result) = Declared(call, leaf);
        return (ListCall.Of(method, call.Arguments), result);
    }

    /// <summary>
    /// Refuses <paramref name="call"/> of <paramref name="leaf"/> when the type arguments it is <paramref name="given"/>
    /// are other than one per type parameter <paramref name="declared"/>, Floor.ckh's declaration of the leaf, declares.
    /// </summary>
    private void RequireTypeArguments(HirCall call, HirPathSegment leaf, HirFn declared, int given)
    {
        var takes = declared.Signature.Generics?.Parameters.Count ?? 0;
        if (given == takes)
        {
            return;
        }

        throw Refuse.At(sink, call.Span, leaf.Name,
            $"`Floor::{leaf.Name.Text}` takes {Plural.Of(takes, "type argument")}, and this call gives it {given}",
            "Give a Floor leaf one type argument per type parameter Floor.ckh declares, as in `Floor::ishl<i64, u8>(a, n)`.", ErrorCodes.TypeArity);
    }

    /// <summary>
    /// Holds <paramref name="call"/> of <paramref name="leaf"/> to Floor.ckh's declaration of it: one argument per type
    /// parameter, read in the function the call is written in, a type for a type parameter, each one its guard lists,
    /// and a number for a value parameter, and one value per parameter, of the parameter's type at them. Answers the
    /// type arguments and the result at them.
    /// </summary>
    private (IReadOnlyList<CkType> Types, CkType Result) Declared(HirCall call, HirPathSegment leaf)
    {
        var declared = (Refuse.Resolved(leaf.Symbol.Value) as FunctionSymbol)?.Function ?? throw new ReportedRefusal();
        var name = leaf.Name.Text;
        var given = leaf.Arguments!;
        RequireTypeArguments(call, leaf, declared, given.Count);
        var types = written().Values($"Floor::{name}", declared.Signature.Generics!.Parameters, given, call.Span);
        var within = resolver.Within(declared);
        var generics = program.Read(declared.Generics)!;
        foreach (var (parameter, type) in generics.Zip(types).Where(pair => !pair.First.Guard.Admits(pair.Second, program.Roster)))
        {
            throw Refuse.At(sink, leaf.Span, $"`Floor::{name}` takes `{parameter}` as {parameter.Guard.Written}, and {type} is none of them",
                "Give the leaf a type Floor.ckh lists for it.", ErrorCodes.Mismatch);
        }

        IReadOnlyList<CkType?> pinned = types;
        var parameters = declared.Signature.Parameters.Parameters;
        if (call.Arguments.Count != parameters.Count)
        {
            throw Refuse.At(sink, call.Span, $"`Floor::{name}` takes {parameters.Count} values, and the call gives {call.Arguments.Count}",
                "Call a Floor leaf as Floor.ckh declares it, as in `Floor::iadd<i64>(a, b)`.", ErrorCodes.Arity);
        }

        var lent = declared.Signature.Parameters.Lent(call.Arguments);
        lending.Lend(call, lent);
        foreach (var (argument, parameter) in call.Arguments.Zip(parameters))
        {
            expect(argument, Substitution.Of(within.ResolveParameter(parameter.Type!), declared, pinned));
        }

        return (types, Substitution.Of(within.Resolve(declared.Signature.Returns), declared, pinned));
    }
}
