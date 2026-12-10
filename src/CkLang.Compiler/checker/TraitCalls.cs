using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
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
/// pins the impl's type parameters from the receiver, as a call to a generic function pins its own. A method of a
/// stdlib impl whose body is a leaf of every list, as `len` of the impl of `Collection` every list has, is that leaf
/// in place, however the call names it.
/// </summary>
public sealed class TraitCalls(TraitRoster roster, Func<TypeParameter, IReadOnlyList<HirTrait>> given, HirPhase phase, ErrorSink sink)
{
    /// <summary>The trait <paramref name="path"/> starts at, or null when it starts at no trait.</summary>
    public static HirTrait? Reaches(HirPath path) => (path.Segments[0].Symbol.Value as TraitSymbol)?.Trait;

    /// <summary>
    /// The receiver whose type finds the impl of `Trait::method(x)`, its first argument. A path that names the impl by
    /// its type, as in `Trait&lt;T&gt;::method`, never asks: <see cref="ByType"/> resolved it before.
    /// </summary>
    public HirExpression Receiver(HirPath path, HirCall call)
    {
        var (owner, member) = Method(path);
        return call.Arguments.FirstOrDefault() ?? throw Refuse.At(sink, call,
            $"`{Spans.Text(path)}` takes the impl from its first argument, and has none",
            $"Name the impl by its type, as in `{owner.Name.Text}<T>::{member.Name.Text}()`.", ErrorCodes.TraitCallWithoutImpl);
    }

    /// <summary>
    /// <paramref name="call"/> resolved before any of its arguments is read, when it is `Trait&lt;T&gt;::method(a)`: the
    /// method of the impl its written types name, as <paramref name="resolver"/> reads them where the call is written,
    /// whose type parameters those types pin, so each argument is fitted at them. Null for any other call, which its
    /// receiver resolves.
    /// </summary>
    public ResolvedCall? ByType(HirCall call, TypeResolver resolver)
    {
        if (call.Callee is not HirPath path || Reaches(path) is not { } trait)
        {
            return null;
        }

        var (owner, member) = Method(path);
        if (owner.Arguments is not { } types)
        {
            return null;
        }

        var key = ImplSignatures.Key(trait, types, owner.Span, resolver);
        var held = roster.Impl(trait, key);
        if (held is null && Rostered(trait, key))
        {
            return ByDeclaration(call, trait, member, key);
        }

        if (held is null)
        {
            throw Refuse.At(sink, owner.Span, $"`{HirPrinter.Written(owner)}` has no impl", "Call the trait at a type it is implemented for.", ErrorCodes.NoTraitImpl);
        }

        var method = held.Impl.Methods.FirstOrDefault(candidate => candidate.Name.Text == member.Name.Text && candidate.Signature.Parameters.Parameters.Count == call.Arguments.Count)
            ?? throw ArityOf(member, call.Arguments.Count);
        return Keyed(held, method, call.Arguments, key);
    }

    /// <summary>
    /// Whether <paramref name="trait"/> at <paramref name="key"/> is `Roster&lt;Listed&gt;`, the roster of the actors
    /// a project's config lists, whose one impl every project makes in its roster file and the stdlib never holds.
    /// </summary>
    private static bool Rostered(HirTrait trait, IReadOnlyList<CkType> key)
    {
        if (!trait.Head.Name.Is(ActorDesugaring.RosterTrait))
        {
            return false;
        }

        return key is [DistinctType { Name: ActorDesugaring.ListedType }];
    }

    /// <summary>
    /// <paramref name="call"/> of <paramref name="member"/> of <paramref name="trait"/> at <paramref name="key"/>, whose
    /// impl is not at hand where the call is read: the trait's declaration of the method, which the call is checked
    /// against, and which each specialisation, in each program, resolves to the method of the impl at the concrete key.
    /// </summary>
    private ResolvedCall ByDeclaration(HirCall call, HirTrait trait, HirPathSegment member, IReadOnlyList<CkType> key)
    {
        var method = trait.Methods.FirstOrDefault(candidate => candidate.Name.Text == member.Name.Text && candidate.Signature.Parameters.Parameters.Count == call.Arguments.Count)
            ?? throw ArityOf(member, call.Arguments.Count);
        return new ResolvedCall(method, null, call.Arguments, 0) { Given = trait, Keyed = key, Types = key, At = call };
    }

    /// <summary>
    /// `Trait::method(x, a)`: the method an impl of <paramref name="trait"/> gives <paramref name="receives"/>, the type
    /// of `x`. Stops silently on a method the resolver refused, which it reported already.
    /// </summary>
    public ResolvedCall Resolve(HirPath path, HirTrait trait, HirExpression receiver, CkType receives, IReadOnlyList<HirExpression> arguments)
    {
        var member = Method(path).Member;
        Refuse.Resolved(member.Symbol.Value);
        return OnValue(trait, member.Span, member.Name, receiver, receives, arguments);
    }

    /// <summary>
    /// `x.m(a)`: the method `m` an impl gives <paramref name="receives"/>, the type of `x`, called with `x` first. Stops
    /// silently on a method the resolver refused, which it reported already.
    /// </summary>
    public ResolvedCall Resolve(HirField method, CkType receives, IReadOnlyList<HirExpression> arguments)
    {
        Refuse.Resolved(method.Symbol.Value);
        return OnValue(null, method.Span, method.Name, method.Target, receives, [method.Target, .. arguments]);
    }

    /// <summary>
    /// The leaf of every list a call of <paramref name="function"/> is in place, or null when the call calls it: a
    /// method of a stdlib impl whose body is the leaf over its first parameter, as `fn len(c: List&lt;T, size: n&gt;)
    /// -> Int = Floor::slots(c)`, whose body the checker read before any program's. `xs.len()`,
    /// `Collection::len(xs)` and `Collection&lt;List&lt;Int, size: 4&gt;, 4&gt;::len(xs)` each find it.
    /// </summary>
    public ListMethod? Leaf(HirFn function)
    {
        if (roster.InProgram(function))
        {
            return null;
        }

        if (function.Declares.Value is not ImplMethodSymbol)
        {
            return null;
        }

        if (function.Body is not { Statements: [], Tail: HirCall tail } || !tail.OfList.Holds(phase))
        {
            return null;
        }

        if (function.Signature.Parameters.Parameters is not [var receiver, ..])
        {
            return null;
        }

        if (tail.OfList.Read(phase) is not { List: HirName list } leaf)
        {
            return null;
        }

        if (list.Name.Text != receiver.Name.Text)
        {
            return null;
        }

        return leaf.Method;
    }

    /// <summary>The trait and the method a trait call's path names, `Trait::method` or `Trait&lt;T&gt;::method`, which the resolver checked.</summary>
    private static (HirPathSegment Owner, HirPathSegment Member) Method(HirPath path) =>
        path.Segments is [var owner, var member] ? (owner, member) : throw new ReportedRefusal();

    /// <summary>
    /// The specialisation of <paramref name="given"/>, a method a guard gave a type parameter, where the receiver is the
    /// concrete <paramref name="receives"/>: the method of the one impl of the guard's trait at it, the coherence entry
    /// the call was admitted through.
    /// </summary>
    public ResolvedCall Specialised(ResolvedCall given, DispatchKey key)
    {
        var trait = given.Given!;
        if (given.Keyed is not null)
        {
            return Keyed(given, key);
        }

        var receives = key.Types[0];
        var receiver = given.Arguments[0];
        var answer = roster.Method(trait, given.Function.Name.Text, given.Arguments.Count, [receives], receiver.Span, given.Function.Name)
            ?? throw new InvalidOperationException(
                $"`{trait.Head.Name.Text}<{receives}>` has no impl, though the call that pinned the receiver was admitted only at a type with one");
        return Answered(answer, given.Arguments);
    }

    /// <summary>
    /// The specialisation of <paramref name="given"/>, a method of a trait its caller names by its own type parameters,
    /// at the concrete types <paramref name="key"/>: the method of the one impl at them, which pins the impl's type
    /// parameters. A trait with no impl at them is refused at the call, where the types were written.
    /// </summary>
    private ResolvedCall Keyed(ResolvedCall given, DispatchKey key)
    {
        var trait = given.Given!;
        var name = given.Function.Name.Text;
        var applied = DataType.Applied(trait.Head.Name.Text, trait.Head.Generics?.Parameters ?? [], key.Types);
        var held = roster.Impl(trait, key.Types) ?? throw Refuse.At(sink, given.At!, $"`{applied}` has no impl",
            "Call the trait at types it is implemented for.", ErrorCodes.NoTraitImpl);
        var method = held.Impl.Methods.First(candidate => candidate.Name.Text == name && candidate.Signature.Parameters.Parameters.Count == given.Arguments.Count);
        return Keyed(held, method, given.Arguments, key.Types);
    }

    /// <summary>
    /// The call of <paramref name="method"/> of the impl <paramref name="held"/>, which the types <paramref name="key"/>
    /// name, with <paramref name="arguments"/>: the key pins the impl's type parameters, and the trait's declaration of
    /// the method names its own.
    /// </summary>
    private ResolvedCall Keyed(HeldImpl held, HirFn method, IReadOnlyList<HirExpression> arguments, IReadOnlyList<CkType> key)
    {
        var trait = TraitRoster.TraitOf(held.Impl);
        return new ResolvedCall(method, null, arguments, 0)
        {
            Types = roster.Pinned(held, key),
            Declared = (trait, ImplSignatures.Declared(trait, method)),
            Inherited = held.Inherited,
        };
    }

    /// <summary>
    /// <paramref name="call"/>, `Trait&lt;A, M&gt;::method(a)`, when the types it names the trait by hold a type parameter
    /// of its caller, as <paramref name="resolve"/> reads them there: the trait's method, whose impl each specialisation
    /// of the caller finds by the concrete types it pins. Null for any other call.
    /// </summary>
    public ResolvedCall? ByTypeParameters(HirCall call, Func<HirType, CkType> resolve)
    {
        if (call.Callee is not HirPath path || Reaches(path) is not { } trait)
        {
            return null;
        }

        var (owner, member) = Method(path);
        if (owner.Arguments is not { } written || written.Any(argument => argument is not HirType))
        {
            return null;
        }

        var types = written.Select(argument => resolve((HirType)argument)).ToList();
        if (!types.Any(Substitution.Holds))
        {
            return null;
        }

        return ByDeclaration(call, trait, member, types);
    }

    /// <summary>
    /// The method <paramref name="name"/> of <paramref name="trait"/>, or of any trait when it is null, at
    /// <paramref name="receives"/>: an impl's method at a concrete type, and the trait's own method when a guard gives
    /// it to a type parameter, which each specialisation resolves to its impl's. <paramref name="at"/> is the node that
    /// holds the name.
    /// </summary>
    private ResolvedCall OnValue(HirTrait? trait, HirSpan at, Token name, HirExpression receiver, CkType receives, IReadOnlyList<HirExpression> arguments)
    {
        if (receives.Refused())
        {
            throw new ReportedRefusal();
        }

        if (Given(trait, at, name, receiver, receives, arguments.Count) is var (giving, declared))
        {
            return new ResolvedCall(declared, null, arguments, 1) { Given = giving };
        }

        var answer = roster.Method(trait, name.Text, arguments.Count, [receives], at, name)
            ?? throw TypeParameters.Lacks(receiver, receives, $"no method `{name.Text}`", sink)
                ?? NoMethod(at, name, receives, arguments.Count);
        return Answered(answer, arguments);
    }

    /// <summary>
    /// The call an operator application makes of <paramref name="answer"/>, the method of an impl whose body is its own,
    /// with its <paramref name="operands"/> in order, every one typed to find the method.
    /// </summary>
    public ResolvedCall Operator(ImplMethod answer, IReadOnlyList<HirExpression> operands) => Answered(answer, operands) with { Typed = operands.Count };

    /// <summary>
    /// The call of <paramref name="answer"/>, the method of an impl, with the receiver first, the trait's declaration of
    /// the method, and how it reads at a newtype that inherits it.
    /// </summary>
    private ResolvedCall Answered(ImplMethod answer, IReadOnlyList<HirExpression> arguments)
    {
        var ((impl, inherited), method) = answer;
        var trait = TraitRoster.TraitOf(impl);
        return new(method, new Provided(null, impl.Written), arguments, 1)
        {
            Declared = (trait, ImplSignatures.Declared(trait, method)),
            Inherited = inherited,
        };
    }

    /// <summary>The refusal of a call at <paramref name="arity"/> of <paramref name="name"/>, which no impl gives <paramref name="receives"/> at that arity.</summary>
    private ReportedRefusal NoMethod(HirSpan at, Token name, CkType receives, int arity)
    {
        var arities = roster.Arities(name.Text);
        var message = arities.Count == 0 || arities.Contains(arity)
            ? $"{receives} has no method `{name.Text}`"
            : $"{receives} has no method `{name.Text}` of {Plural.Of(arity, "parameter")}";
        var help = arities.Count == 0 || arities.Contains(arity)
            ? $"Call a method an impl gives {receives}, or read a field without `()`."
            : $"A method `{name.Text}` takes {string.Join(" or ", arities)} parameters, the receiver among them.";
        return Refuse.At(sink, at, name, message, help, ErrorCodes.NoMethod);
    }

    /// <summary>The refusal of a call of a member of an impl written by type that the impl declares at no <paramref name="arity"/>.</summary>
    private ReportedRefusal ArityOf(HirPathSegment member, int arity) =>
        Refuse.At(sink, member.Span, member.Name, $"`{member.Name.Text}` has no method of {Plural.Of(arity, "parameter")}",
            $"A method `{member.Name.Text}` takes {string.Join(" or ", roster.Arities(member.Name.Text))} parameters, the receiver among them.", ErrorCodes.NoMethod);

    /// <summary>The one trait method a trait <paramref name="receives"/> has gives as <paramref name="name"/>, or null.</summary>
    private (HirTrait Trait, HirFn Method)? Given(HirTrait? trait, HirSpan at, Token name, HirExpression receiver, CkType receives, int arguments)
    {
        var gives = receives is TypeParameter parameter ? TypeParameters.Gives(receiver, parameter, given(parameter), trait, name.Text, arguments, sink) : [];
        if (gives.Count <= 1)
        {
            return gives.Count == 0 ? null : gives[0];
        }

        var traits = gives.Select(candidate => candidate.Trait.Head.Name.Text).ToList();
        throw Refuse.At(sink, at, name,
            $"method `{name.Text}` is ambiguous: `{receives}` is {string.Join(" and ", traits)}, and each declares it",
            $"Name the trait to choose, as in `{traits[0]}::{name.Text}(…)`.", ErrorCodes.AmbiguousMethod);
    }

}
