using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves a call to a trait method, at compile time, to the one impl method that answers it, through the roster the
/// operators resolve through. `Double&lt;Int&gt;::twice(21)` names the impl by its type. `x.twice()` is a method on
/// the value, and `Double::twice(x)` names the trait alone: both find the impl from the type of the receiver, the
/// method's first parameter, which the checker types and hands in. On a type parameter, the method is the one a trait
/// it has where the call is read gives, which <paramref name="given"/> answers, and each specialisation resolves it the
/// same way at its concrete receiver. A method of a generic impl answers every receiver its impl covers, and the call
/// pins the impl's type parameters from the receiver, as a call to a generic function pins its own.
/// </summary>
public sealed class TraitCalls(TraitRoster roster, Func<TypeParameter, IReadOnlyList<HirTrait>> given, ErrorSink sink)
{
    /// <summary>The methods every list has, which no impl gives it, by their names.</summary>
    private static readonly IReadOnlyDictionary<string, ListMethod> ListMethods = new Dictionary<string, ListMethod>(StringComparer.Ordinal)
    {
        ["len"] = ListMethod.Len, ["pos"] = ListMethod.Pos, ["clear"] = ListMethod.Clear,
    };

    /// <summary>The trait <paramref name="path"/> starts at, or null when it starts at no trait.</summary>
    public static HirTrait? Reaches(HirPath path) => (path.Segments[0].Symbol.Value as TraitSymbol)?.Trait;

    /// <summary>
    /// The receiver whose type finds the impl of `Trait::method(x)`, or null when the path names the impl by its type,
    /// as in `Trait&lt;T&gt;::method`.
    /// </summary>
    public HirExpression? Receiver(HirPath path, HirCall call)
    {
        var (owner, member) = Method(path);
        return owner.Arguments is not null ? null : call.Arguments.FirstOrDefault() ?? throw Refuse.At(sink, call,
            $"`{Refuse.Text(path)}` takes the impl from its first argument, and has none",
            $"Name the impl by its type, as in `{owner.Name.Text}<T>::{member.Name.Text}()`.");
    }

    /// <summary>`Trait&lt;T&gt;::method(a)`: the method of the impl the path names by its type.</summary>
    public ResolvedCall Resolve(HirPath path, HirTrait trait, IReadOnlyList<HirExpression> arguments)
    {
        var (owner, member) = Method(path);
        var impl = (owner.Arguments is { } types ? roster.Impl(trait, types, owner.Span) : null) ?? throw Refuse.At(sink, owner.Span,
            $"`{Refuse.Text(owner.Span)}` has no impl", "Call the trait at a type it is implemented for.");
        var method = impl.Methods.FirstOrDefault(candidate => candidate.Name.Text == member.Name.Text) ?? throw new ReportedRefusal();
        return new ResolvedCall(Checked(impl, method, member.Span, member.Name), null, arguments, 0);
    }

    /// <summary>`Trait::method(x, a)`: the method an impl of <paramref name="trait"/> gives <paramref name="receives"/>, the type of `x`.</summary>
    public ResolvedCall Resolve(HirPath path, HirTrait trait, HirExpression receiver, CkType receives, IReadOnlyList<HirExpression> arguments)
    {
        var member = Method(path).Member;
        return OnValue(trait, member.Span, member.Name, receiver, receives, arguments);
    }

    /// <summary>
    /// `x.m(a)`: the method `m` an impl gives <paramref name="receives"/>, the type of `x`, called with `x` first. Null
    /// when `x.len()`, `x.pos()` or `x.clear()` calls a method every list has, a String too, which
    /// <see cref="ListMethodOf"/> names: no impl gives a list a method of that name. Stops silently on a method the
    /// resolver refused, which it reported already.
    /// </summary>
    public ResolvedCall? Resolve(HirField method, CkType receives, IReadOnlyList<HirExpression> arguments)
    {
        Refuse.Resolved(method.Symbol.Value);
        if (!ListMethods.ContainsKey(method.Name.Text) || receives is not ListType)
        {
            return OnValue(null, method.Span, method.Name, method.Target, receives, [method.Target, .. arguments]);
        }

        return roster.Method(null, method.Name.Text, [receives], method.Span, method.Name) is { } found
            ? OnValue(null, method.Span, method.Name, method.Target, receives, [method.Target, .. arguments], found)
            : null;
    }

    /// <summary>Whether <paramref name="method"/> names `clear`, the method every list has that empties it in place.</summary>
    public static bool Empties(HirField method) => ListMethods.TryGetValue(method.Name.Text, out var listed) && listed == ListMethod.Clear;

    /// <summary>
    /// Whether <paramref name="method"/> called on a value of <paramref name="receives"/> is the clear every list has,
    /// which empties it in place: the receiver is a list, and no impl gives it a method of that name, as
    /// <see cref="Resolve(HirField, CkType, IReadOnlyList{HirExpression})"/> decides.
    /// </summary>
    public bool Empties(HirField method, CkType receives) => Empties(method) && receives is ListType && !Gives(method, receives);

    /// <summary>Whether an impl gives <paramref name="receives"/> the method <paramref name="method"/> names.</summary>
    public bool Gives(HirField method, CkType receives) => roster.Method(null, method.Name.Text, [receives], method.Span, method.Name) is not null;

    /// <summary>The method every list has that <paramref name="method"/> names, which <see cref="Resolve(HirField, CkType, IReadOnlyList{HirExpression})"/> answered null for.</summary>
    public static ListMethod ListMethodOf(HirField method) => ListMethods[method.Name.Text];

    /// <summary>The trait and the method a trait call's path names, `Trait::method` or `Trait&lt;T&gt;::method`, which the resolver checked.</summary>
    private static (HirPathSegment Owner, HirPathSegment Member) Method(HirPath path) =>
        path.Segments is [var owner, { Arguments: null } member] ? (owner, member) : throw new ReportedRefusal();

    /// <summary>
    /// The specialisation of <paramref name="given"/>, a method a guard gave a type parameter, where the receiver is the
    /// concrete <paramref name="receives"/>: the method of the one impl of the guard's trait at it, the coherence entry
    /// the call was admitted through.
    /// </summary>
    public ResolvedCall Specialised(ResolvedCall given, CkType receives)
    {
        var trait = given.Given!;
        var receiver = given.Arguments[0];
        var (impl, method) = roster.Method(trait, given.Function.Name.Text, [receives], receiver.Span, given.Function.Name)
            ?? throw new InvalidOperationException(
                $"`{trait.Head.Name.Text}<{receives}>` has no impl, though the call that pinned the receiver was admitted only at a type with one");
        return Answered(impl, method, Refuse.Written(receiver), null, given.Arguments);
    }

    /// <summary>
    /// The method <paramref name="name"/> of <paramref name="trait"/>, or of any trait when it is null, at
    /// <paramref name="receives"/>: an impl's method at a concrete type, and the trait's own method when a guard gives
    /// it to a type parameter, which each specialisation resolves to its impl's. <paramref name="found"/> is the impl
    /// method the roster answered already, when it was asked. <paramref name="at"/> is the node that holds the name.
    /// </summary>
    private ResolvedCall OnValue(HirTrait? trait, HirSpan at, Token name, HirExpression receiver, CkType receives, IReadOnlyList<HirExpression> arguments,
        (HirImpl Impl, HirFn Method)? found = null)
    {
        if (receives.Refused())
        {
            throw new ReportedRefusal();
        }

        if (Given(trait, at, name, receiver, receives) is var (giving, declared))
        {
            return new ResolvedCall(declared, null, arguments, 1) { Given = giving };
        }

        var (impl, method) = found ?? roster.Method(trait, name.Text, [receives], at, name)
            ?? throw TypeParameters.Lacks(receiver, receives, $"no method `{name.Text}`", sink)
                ?? Refuse.At(sink, at, name, $"{receives} has no method `{name.Text}`",
                    $"Call a method an impl gives {receives}, or read a field without `()`.");
        return Answered(impl, method, at, name, arguments);
    }

    /// <summary>
    /// The call <paramref name="application"/> makes of <paramref name="method"/> of <paramref name="impl"/>, a
    /// program's impl, with its <paramref name="operands"/> in order, every one typed to find the method.
    /// </summary>
    public ResolvedCall Operator(HirImpl impl, HirFn method, HirApply application, IReadOnlyList<HirExpression> operands) =>
        Answered(impl, method, application.Span, application.Operator, operands) with { Typed = operands.Count };

    /// <summary>
    /// The call of <paramref name="method"/> of <paramref name="impl"/>, which answers it, with the receiver first, and
    /// the trait's declaration of the method; a stdlib impl's is refused at <paramref name="name"/>, or at
    /// <paramref name="at"/> when it is null.
    /// </summary>
    private ResolvedCall Answered(HirImpl impl, HirFn method, HirSpan at, Token? name, IReadOnlyList<HirExpression> arguments)
    {
        var answer = Checked(impl, method, at, name);
        var trait = TraitRoster.TraitOf(impl);
        return new(answer, new Provided(null, impl.Written), arguments, 1)
        {
            Declared = (trait, trait.Methods.First(declared => declared.Name.Text == method.Name.Text)),
        };
    }

    /// <summary>The one trait method a trait <paramref name="receives"/> has gives as <paramref name="name"/>, or null.</summary>
    private (HirTrait Trait, HirFn Method)? Given(HirTrait? trait, HirSpan at, Token name, HirExpression receiver, CkType receives)
    {
        var gives = receives is TypeParameter parameter ? TypeParameters.Gives(receiver, parameter, given(parameter), trait, name.Text, sink) : [];
        if (gives.Count <= 1)
        {
            return gives.Count == 0 ? null : gives[0];
        }

        var traits = gives.Select(candidate => candidate.Trait.Head.Name.Text).ToList();
        throw Refuse.At(sink, at, name,
            $"method `{name.Text}` is ambiguous: `{receives}` is {string.Join(" and ", traits)}, and each declares it",
            $"Name the trait to choose, as in `{traits[0]}::{name.Text}(…)`.", ErrorCodes.AmbiguousMethod);
    }

    /// <summary>A stdlib impl's body is one Floor leaf, which its operator reaches; a call reaches a program's impls only.</summary>
    private HirFn Checked(HirImpl impl, HirFn method, HirSpan at, Token? name) =>
        roster.InProgram(impl) ? method : throw (name is null ? Refuse.At(sink, at, Message(impl, method), StdlibHelp) : Refuse.At(sink, at, name, Message(impl, method), StdlibHelp));

    private const string StdlibHelp = "Write the operator, as in `a + b`.";

    private static string Message(HirImpl impl, HirFn method) =>
        $"`{impl.Written}::{method.Name.Text}` is the stdlib's, which an operator reaches, not a call";
}
