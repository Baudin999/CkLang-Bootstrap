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
/// pins the impl's type parameters from the receiver, as a call to a generic function pins its own. A method of a
/// stdlib impl whose body is a leaf of every list, as `len` of the impl of `Collection` every list has, is that leaf
/// in place, however the call names it.
/// </summary>
public sealed class TraitCalls(TraitRoster roster, Func<TypeParameter, IReadOnlyList<HirTrait>> given, HirPhase phase, ErrorSink sink)
{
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

    /// <summary>
    /// `Trait&lt;T&gt;::method(a)`: the method of the impl the path names by its type, whose type parameters the types
    /// the path writes pin, so each argument is fitted at them.
    /// </summary>
    public ResolvedCall Resolve(HirPath path, HirTrait trait, IReadOnlyList<HirExpression> arguments)
    {
        var (owner, member) = Method(path);
        var types = owner.Arguments ?? throw new InvalidOperationException("compiler bug: a trait call that names no impl by its type takes it from its receiver");
        var impl = roster.Impl(trait, types, owner.Span) ?? throw Refuse.At(sink, owner.Span,
            $"`{Refuse.Text(owner.Span)}` has no impl", "Call the trait at a type it is implemented for.");
        var method = impl.Methods.FirstOrDefault(candidate => candidate.Name.Text == member.Name.Text) ?? throw new ReportedRefusal();
        var checkedMethod = Checked(impl, method, member.Span, member.Name);
        return new ResolvedCall(checkedMethod, null, arguments, 0) { Types = roster.Pinned(impl, checkedMethod, types, owner.Span) };
    }

    /// <summary>
    /// <paramref name="call"/> resolved before any of its arguments is read, when it is `Trait&lt;T&gt;::method(a)`, whose
    /// written types name the impl; null for any other call, which its receiver resolves.
    /// </summary>
    public ResolvedCall? ByType(HirCall call)
    {
        if (call.Callee is not HirPath path || Reaches(path) is not { } trait)
        {
            return null;
        }

        if (Method(path).Owner.Arguments is null)
        {
            return null;
        }

        return Resolve(path, trait, call.Arguments);
    }

    /// <summary>`Trait::method(x, a)`: the method an impl of <paramref name="trait"/> gives <paramref name="receives"/>, the type of `x`.</summary>
    public ResolvedCall Resolve(HirPath path, HirTrait trait, HirExpression receiver, CkType receives, IReadOnlyList<HirExpression> arguments)
    {
        var member = Method(path).Member;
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
    /// The receiver of <paramref name="call"/> when the call is the clear of every list at <paramref name="receives"/>,
    /// else null; asked before the receiver is read, so a receiver that names a slot is a place. <paramref name="byType"/>
    /// is the call resolved already when it names its impl by type. Otherwise the call finds its method as it will once
    /// its receiver is read, `x.clear()` among every impl and `Trait::clear(x)` among the trait's, but refuses nothing:
    /// a call it answers null for is resolved as any is, and refused there.
    /// </summary>
    public HirExpression? Clears(HirCall call, ResolvedCall? byType, CkType receives)
    {
        if (byType is not null)
        {
            return Leaf(byType.Function) == ListMethod.Clear ? byType.Arguments.FirstOrDefault() : null;
        }

        if (Reached(call, receives) is not var (function, receiver))
        {
            return null;
        }

        if (Leaf(function) != ListMethod.Clear)
        {
            return null;
        }

        return receiver;
    }

    /// <summary>
    /// The method <paramref name="call"/>, `x.m()` or `Trait::m(x)`, reaches where x is of <paramref name="receives"/>,
    /// and x; null for any other call, or when the roster holds no one method there. It refuses nothing.
    /// </summary>
    private (HirFn Function, HirExpression Receiver)? Reached(HirCall call, CkType receives)
    {
        if (call.Callee is HirField method)
        {
            return roster.Only(null, method.Name.Text, [receives]) is (_, var found) ? (found, method.Target) : null;
        }

        if (call.Callee is not HirPath { Segments: [{ Arguments: null }, { Arguments: null } member] } path)
        {
            return null;
        }

        if (Reaches(path) is not { } trait || call.Arguments is not [var receiver, ..])
        {
            return null;
        }

        return roster.Only(trait, member.Name.Text, [receives]) is (_, var reached) ? (reached, receiver) : null;
    }

    /// <summary>
    /// The leaf of every list a call of <paramref name="function"/> is in place, or null when the call calls it: a
    /// method of a stdlib impl whose body is the leaf over its first parameter, as
    /// `fn len(c: List&lt;T, n&gt;) -> Int = Floor::slots&lt;T, n&gt;(c)`, whose body the checker read before any program's.
    /// `xs.len()`, `Collection::len(xs)` and `Collection&lt;List&lt;Int, 4&gt;, 4&gt;::len(xs)` each find it.
    /// </summary>
    public ListMethod? Leaf(HirFn function)
    {
        if (roster.InProgram(function))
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
    /// it to a type parameter, which each specialisation resolves to its impl's. <paramref name="at"/> is the node that
    /// holds the name.
    /// </summary>
    private ResolvedCall OnValue(HirTrait? trait, HirSpan at, Token name, HirExpression receiver, CkType receives, IReadOnlyList<HirExpression> arguments)
    {
        if (receives.Refused())
        {
            throw new ReportedRefusal();
        }

        if (Given(trait, at, name, receiver, receives) is var (giving, declared))
        {
            return new ResolvedCall(declared, null, arguments, 1) { Given = giving };
        }

        var (impl, method) = roster.Method(trait, name.Text, [receives], at, name)
            ?? throw TypeParameters.Lacks(receiver, receives, $"no method `{name.Text}`", sink)
                ?? Refuse.At(sink, at, name, $"{receives} has no method `{name.Text}`",
                    $"Call a method an impl gives {receives}, or read a field without `()`.", ErrorCodes.NoMethod);
        return Answered(impl, method, at, name, arguments);
    }

    /// <summary>
    /// The call <paramref name="application"/> makes of <paramref name="method"/> of <paramref name="impl"/>, an
    /// impl whose body is its own, with its <paramref name="operands"/> in order, every one typed to find the method.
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

    /// <summary>
    /// A call reaches any impl's method as a function, but one that declares type parameters of its own: no call pins
    /// them yet, so it is refused at <paramref name="name"/>, or at <paramref name="at"/> when it is null.
    /// </summary>
    private HirFn Checked(HirImpl impl, HirFn method, HirSpan at, Token? name)
    {
        if (!roster.OwnsGenerics(method))
        {
            return method;
        }

        var message = $"`{impl.Written}::{method.Name.Text}` declares type parameters of its own, which a call does not pin yet";
        throw name is null ? Refuse.At(sink, at, message, OwnGenericsHelp) : Refuse.At(sink, at, name, message, OwnGenericsHelp);
    }

    private const string OwnGenericsHelp = "Call a method that declares no type parameters of its own.";
}
