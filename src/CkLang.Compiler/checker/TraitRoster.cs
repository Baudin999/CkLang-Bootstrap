using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The impl that answers a trait at a key: its own, or one a newtype inherits from its representation, read at the
/// newtype as <see cref="Inherited"/> says, <see cref="Inheritance.None"/> for its own.
/// </summary>
public sealed record HeldImpl(HirImpl Impl, Inheritance Inherited);

/// <summary>The method <see cref="Method"/> of the impl <see cref="Held"/> that answers a call, read as that impl is.</summary>
public sealed record ImplMethod(HeldImpl Held, HirFn Method);

/// <summary>
/// The impls of the stdlib and the program, one roster for both, by the trait each implements. It checks, as each
/// impl is added, that the impl matches its trait, and that no two impls hold one key: the trait at the same types,
/// where an alias is the type it names. A generic impl, `impl Describe&lt;Option&lt;T&gt;&gt;`, holds the key
/// of every instance it covers, so a concrete impl at one of them is a second impl of that key; one at a bare type
/// parameter, which would cover every type, is refused. Which trait an impl names, and which trait and method an
/// operator names, the resolver settled. A newtype has each impl its representation has of a trait it derives, read at
/// it, and a derive beside an impl of its own of that trait is refused, so one source answers each trait: each lookup
/// answers its own impls first, then its representation's, as <see cref="Inheritance"/> reads them.
/// </summary>
public sealed class TraitRoster(HirPhase phase, IReadOnlySet<SourceText> program, HirTrait? widen, HirTrait? literal, StdlibDecimal decimals, LexerRules rules, ErrorSink sink) : ITraitImpls
{
    private const string Separator = ", ";

    private readonly Dictionary<HirTrait, Impls> _byTrait = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<(string Method, int Arity), Answers> _byMethod = [];

    /// <summary>Each impl <see cref="Add"/> refused, whose methods <see cref="LeaveClashed"/> leaves out once signatures are read.</summary>
    private readonly List<HirImpl> _clashed = [];

    /// <summary>Each impl <see cref="Hold"/> refused, whose key it keeps so no other impl takes it, and which answers no lookup.</summary>
    private readonly HashSet<HirImpl> _refused = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each newtype whose derive <see cref="HoldDerives"/> held.</summary>
    private readonly HashSet<HirDistinct> _derivesHeld = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each trait of a derive, or each `derive(*)`, <see cref="HoldDerives"/> refused, which derives nothing.</summary>
    private readonly HashSet<HirNode> _refusedDerives = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The roster of a project's check, with <paramref name="projectPhase"/>, its files <paramref name="projectFiles"/>
    /// and <paramref name="projectSink"/>, holding every impl this one, the stdlib's, holds: the project adds its own
    /// impls to it, and the stdlib's stays as it is.
    /// </summary>
    public TraitRoster Extend(HirPhase projectPhase, IReadOnlySet<SourceText> projectFiles, ErrorSink projectSink)
    {
        var extended = new TraitRoster(projectPhase, projectFiles, widen, literal, decimals, rules, projectSink);
        foreach (var (trait, impls) in _byTrait)
        {
            extended._byTrait.Add(trait, impls.Copy());
        }

        foreach (var (method, answers) in _byMethod)
        {
            extended._byMethod.Add(method, answers.Copy());
        }

        extended._refused.UnionWith(_refused);
        extended._derivesHeld.UnionWith(_derivesHeld);
        extended._refusedDerives.UnionWith(_refusedDerives);
        return extended;
    }

    /// <summary>
    /// Whether a program file holds <paramref name="node"/>, as an impl whose methods' bodies the checker read: the
    /// program is one package, and the stdlib's units another.
    /// </summary>
    public bool InProgram(HirNode node) => program.Contains(node.Span.File);

    /// <summary>Whether <paramref name="node"/> and <paramref name="other"/> lie in one package: the program, or the stdlib.</summary>
    public bool OnePackage(HirNode node, HirNode other) => InProgram(node) == InProgram(other);

    /// <summary>Whether <paramref name="type"/> meets the guard of <paramref name="parameter"/>, an impl's, as <see cref="Meets"/> says.</summary>
    private bool Admits(TypeParameter parameter, CkType type) => Meets(parameter.Guard, type);

    /// <summary>
    /// The trait <paramref name="impl"/> implements, which the resolver settled, or the stop of what reads it when the
    /// resolver refused it: a name that is no trait, or a type that names none.
    /// </summary>
    public static HirTrait TraitOf(HirImpl impl)
    {
        if (impl.Trait is not HirNamedType named)
        {
            throw new ReportedRefusal();
        }

        if (Refuse.Resolved(named.Symbol.Value) is not TraitSymbol trait)
        {
            throw new InvalidOperationException($"compiler bug: the impl `{impl.Written}` names no trait, which the resolver refuses");
        }

        return trait.Trait;
    }

    /// <summary>The key of each impl of <paramref name="trait"/>, in declaration order.</summary>
    public IEnumerable<IReadOnlyList<CkType>> Keys(HirTrait trait) => _byTrait.GetValueOrDefault(trait)?.Keys ?? [];

    /// <summary>Each impl of <paramref name="trait"/> with its key, in declaration order.</summary>
    public IEnumerable<(HirImpl Impl, IReadOnlyList<CkType> Key)> Declared(HirTrait trait) => _byTrait.GetValueOrDefault(trait)?.Declared ?? [];

    /// <summary>The key of each impl of <paramref name="trait"/> declared before <paramref name="impl"/>, in declaration order.</summary>
    private IEnumerable<IReadOnlyList<CkType>> Before(HirTrait trait, HirImpl impl) => _byTrait.GetValueOrDefault(trait)?.Before(impl) ?? [];

    /// <summary>
    /// The impl of <paramref name="trait"/> at the concrete types <paramref name="key"/>, or null: its own, or, where the
    /// key holds a newtype that inherits the trait, the one at its representation, read at it. An impl
    /// <see cref="Hold"/> refused answers none, and keeps out the one the newtype would inherit.
    /// </summary>
    public HeldImpl? Impl(HirTrait trait, IReadOnlyList<CkType> key)
    {
        if (_byTrait.GetValueOrDefault(trait)?.Held(key, Admits) is { } own)
        {
            if (_refused.Contains(own))
            {
                return null;
            }

            return new HeldImpl(own, Inheritance.None);
        }

        if (Inheritance.Over(key) is not { } step || !Inherits(trait, step.Outer))
        {
            return null;
        }

        if (Impl(trait, step.Down(key)) is not { } inherited)
        {
            return null;
        }

        return inherited with { Inherited = step.Through(inherited.Inherited) };
    }

    /// <summary>
    /// Whether <paramref name="newtype"/> inherits <paramref name="trait"/> from its representation: it derives the
    /// trait, by a derive no refusal took away. <see cref="HoldDerives"/> refuses a derive beside an impl of the newtype's
    /// own, so one source answers each trait.
    /// </summary>
    private bool Inherits(HirTrait trait, DistinctType newtype) => Derives(newtype.Declaration, trait);

    /// <summary>Whether <paramref name="newtype"/> derives <paramref name="trait"/>, by `derive(*)` or by naming it, in a derive not refused.</summary>
    private bool Derives(HirDistinct newtype, HirTrait trait)
    {
        if (newtype.Derive is HirDeriveEvery every)
        {
            return !_refusedDerives.Contains(every);
        }

        if (newtype.Derive is not HirDeriveTraits listed)
        {
            return false;
        }

        foreach (var derived in listed.Traits.Traits)
        {
            if (Named(derived) == trait && !_refusedDerives.Contains(derived))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>The trait <paramref name="derived"/>, a trait a derive names, resolved to; null where the resolver refused it.</summary>
    private static HirTrait? Named(HirType derived)
    {
        if (derived is not HirNamedType { Symbol.Value: TraitSymbol named })
        {
            return null;
        }

        return named.Trait;
    }

    /// <summary>
    /// Whether <paramref name="newtype"/> declares an impl of <paramref name="trait"/> itself: an impl whose key holds
    /// it at some place.
    /// </summary>
    private bool Declares(HirTrait trait, DistinctType newtype)
    {
        if (_byTrait.GetValueOrDefault(trait) is not { } impls)
        {
            return false;
        }

        return impls.At(newtype).Any();
    }

    /// <summary>
    /// Holds the derive of <paramref name="distinct"/> to its representation, once its representation's own derive is
    /// held, as <see cref="Hold"/> holds an impl to its trait: each trait it names, once, is one the representation
    /// has, as <see cref="Has"/> asks, and one it declares no impl of, and a `derive(*)` stands beside no impl of a trait
    /// the representation has, since one source answers each trait. A trait refused, or a `derive(*)` refused, derives
    /// nothing. <paramref name="resolver"/> reads the newtype where each value parameter stands for itself.
    /// </summary>
    public void HoldDerives(HirDistinct distinct, TypeResolver resolver)
    {
        if (distinct.Derive is not { } derive)
        {
            return;
        }

        if (_derivesHeld.Contains(distinct))
        {
            return;
        }

        _derivesHeld.Add(distinct);

        var newtype = resolver.Itself(distinct);
        if (newtype.Representation is DistinctType inner)
        {
            HoldDerives(inner.Declaration, resolver);
        }

        if (derive is HirDeriveEvery every)
        {
            HoldEvery(newtype, every);
            return;
        }

        if (derive is not HirDeriveTraits listed)
        {
            return;
        }

        var named = new List<HirTrait>();
        foreach (var derived in listed.Traits.Traits)
        {
            if (!Holds(newtype, derived, named))
            {
                _refusedDerives.Add(derived);
            }
        }
    }

    /// <summary>
    /// Refuses <paramref name="every"/>, the `derive(*)` of <paramref name="newtype"/>, beside each impl the newtype
    /// declares of a trait its representation has.
    /// </summary>
    private void HoldEvery(DistinctType newtype, HirDeriveEvery every)
    {
        var owner = newtype.Declaration.Name.Text;
        foreach (var trait in _byTrait.Keys)
        {
            if (!Declares(trait, newtype) || !Has(trait, newtype))
            {
                continue;
            }

            var name = trait.Head.Name.Text;
            Refuse.At(sink, every.Span, $"`{owner}` derives every trait of its representation and declares an impl of `{name}`, which it has; one source answers each trait",
                $"List the traits `{owner}` derives, leaving out `{name}`, or remove the impl.", ErrorCodes.DeriveBesideImpl);
            _refusedDerives.Add(every);
        }
    }

    /// <summary>
    /// Whether <paramref name="derived"/>, a trait <paramref name="newtype"/> derives after <paramref name="named"/>, the
    /// traits named before it, holds. It does not, and is reported, where it is named twice, its representation does not
    /// have it or the newtype declares an impl of it; nor where the resolver refused its name, which it reported.
    /// </summary>
    private bool Holds(DistinctType newtype, HirType derived, List<HirTrait> named)
    {
        if (Named(derived) is not { } trait)
        {
            return false;
        }

        var at = ((HirNamedType)derived).Name;
        var owner = newtype.Declaration.Name.Text;
        var name = trait.Head.Name.Text;
        if (named.Contains(trait))
        {
            Refuse.At(sink, derived.Span, at, $"`{owner}` derives `{name}` twice", "Name each trait once.", ErrorCodes.DeriveTwice);
            return false;
        }

        named.Add(trait);
        if (!Has(trait, newtype))
        {
            Refuse.At(sink, derived.Span, at, $"`{owner}` derives `{name}`, and its representation {newtype.Representation} has no impl of it",
                $"Derive a trait {newtype.Representation} has, or implement `{name}` for `{owner}` itself.", ErrorCodes.DeriveUnheld);
            return false;
        }

        if (Declares(trait, newtype))
        {
            Refuse.At(sink, derived.Span, at, $"`{owner}` derives `{name}` and declares an impl of it too; one source answers each trait",
                $"Leave `{name}` out of the derive, or remove the impl.", ErrorCodes.DeriveBesideImpl);
            return false;
        }

        return true;
    }

    /// <summary>
    /// Whether the representation of <paramref name="newtype"/> has <paramref name="trait"/> for it: an impl of the trait
    /// at a key the representation stands in, its own or one it inherits, read at the newtype, is a lookup at the
    /// newtype, and <see cref="Impl"/> answers it at the representation, its guards and refusals held. `impl Mul&lt;Meters,
    /// Meters, SquareMeters&gt;` gives a newtype over SquareMeters no Mul: a lookup at it holds Meters first. The lookup is
    /// asked where the newtype's lookup goes, its representation at every place, which is the key itself only where the
    /// key names no newtype: `Mul&lt;Int, Meters, Int&gt;`, read at Meters, is a lookup at `Mul&lt;Meters, Meters,
    /// Meters&gt;`, which goes to `Mul&lt;Int, Int, Int&gt;`.
    /// </summary>
    private bool Has(HirTrait trait, DistinctType newtype)
    {
        var step = new Inheritance([newtype]);
        foreach (var key in Reaching(trait, newtype.Representation))
        {
            var lookup = step.Read(key);
            if (Inheritance.Over(lookup) is not { } over)
            {
                continue;
            }

            if (over.Outer.Declaration != newtype.Declaration)
            {
                continue;
            }

            var goesTo = over.Down(lookup);
            if (Impl(trait, goesTo) is not null)
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>
    /// The key of each impl of <paramref name="trait"/> that <paramref name="type"/> stands in, as <see cref="Impls.At"/>
    /// reads it, and, where the type is a newtype, each its representation stands in, read at the newtype.
    /// </summary>
    private IEnumerable<IReadOnlyList<CkType>> Reaching(HirTrait trait, CkType type)
    {
        var own = _byTrait.GetValueOrDefault(trait)?.At(type) ?? [];
        if (type is not DistinctType newtype)
        {
            return own;
        }

        var step = new Inheritance([newtype]);
        return own.Concat(Reaching(trait, newtype.Representation).Select(step.Read));
    }

    /// <summary>
    /// The type each type parameter of the impl <paramref name="held"/> takes where the types <paramref name="key"/>
    /// name it, as `Collection&lt;List&lt;Int, size: 4&gt;&gt;` pins `E` to Int and `n` to 4: its key, read at the
    /// impl, reaches each. They come first among the type parameters of each of its methods, and a method's own follow
    /// them.
    /// </summary>
    public IReadOnlyList<CkType> Pinned(HeldImpl held, IReadOnlyList<CkType> key)
    {
        var impl = held.Impl;
        var pinned = Pins(impl, held.Inherited.Down(key));
        return [.. pinned.Select(type => type ?? throw new InvalidOperationException(
            $"compiler bug: `{impl.Written}` named by its types pins no type parameter of its own, though its key reaches each"))];
    }

    /// <summary>The impl of <paramref name="trait"/>, a trait of one type parameter, at <paramref name="at"/>, or null.</summary>
    public HeldImpl? Impl(HirTrait trait, CkType at) => Impl(trait, [at]);

    /// <summary>Whether an impl of <paramref name="trait"/> declared at <paramref name="key"/> is one <see cref="Hold"/> refused.</summary>
    public bool Refused(HirTrait trait, IReadOnlyList<CkType> key)
    {
        if (_byTrait.GetValueOrDefault(trait)?.Held(key, Admits) is not { } own)
        {
            return false;
        }

        return _refused.Contains(own);
    }

    /// <summary>
    /// The value the impl of <paramref name="trait"/>, a trait of one type parameter, at <paramref name="at"/>, a
    /// concrete type, fixes for <paramref name="field"/>: what its body writes, at the types its key pins its type
    /// parameters to, as `size: n` of `impl Collection&lt;List&lt;E, size: n&gt;&gt;` is 4 at a
    /// `List&lt;Int, size: 4&gt;`. Null when no impl of the trait holds at the type.
    /// </summary>
    public CkType? Field(HirTrait trait, CkType at, HirTypeParameter field)
    {
        if (Impl(trait, at) is not { } answer)
        {
            return null;
        }

        var impl = answer.Impl;
        var pinned = Pins(impl, [answer.Inherited.Down(at)]);
        return Fixed(impl, trait, field).Accept(new Substitution(new Dictionary<HirNode, IReadOnlyList<CkType?>> { [impl] = pinned }));
    }

    /// <summary>
    /// <paramref name="at"/>, a type the impl of <paramref name="trait"/>, a trait of one type parameter, holds at,
    /// with <paramref name="field"/> set to <paramref name="value"/>: the type the impl's head names where the value
    /// parameter it fixes the field at takes the value, as `List&lt;Int, size: 8&gt;` with `size` set to 2 is
    /// `List&lt;Int, size: 2&gt;` through `impl Collection&lt;List&lt;E, size: n&gt;&gt; { size: n }`. A field the impl
    /// fixes at a value of its own, as `bar: 3`, is set to that value alone, which leaves the type as it is. An
    /// inherited impl names it at the representation, read at the newtype: `newtype Name = String&lt;size: 8&gt;` with
    /// `size` set to 8 is a Name, and set to 2 a `String&lt;size: 2&gt;`. Null when no impl of the trait holds at the
    /// type, or it fixes the field at another value.
    /// </summary>
    public CkType? Set(HirTrait trait, CkType at, HirTypeParameter field, CkType value)
    {
        if (Impl(trait, at) is not { } answer)
        {
            return null;
        }

        var impl = answer.Impl;
        var pinned = Pins(impl, [answer.Inherited.Down(at)]);
        var held = Fixed(impl, trait, field);
        if (held is TypeParameter parameter && parameter.Owner == impl)
        {
            pinned[parameter.Index] = value;
        }

        var substitution = new Substitution(new Dictionary<HirNode, IReadOnlyList<CkType?>> { [impl] = pinned });
        if (!Equals(held.Accept(substitution), value))
        {
            return null;
        }

        var set = impl.Arguments.Read(phase)![0].Accept(substitution);
        return answer.Inherited.Read(set);
    }

    /// <summary>The type each type parameter of <paramref name="impl"/> takes where its key takes <paramref name="key"/>, or null for one it does not reach.</summary>
    private CkType?[] Pins(HirImpl impl, IReadOnlyList<CkType> key)
    {
        var pinned = new CkType?[impl.TypeParameters.Read(phase)!.Count];
        Substitution.Pin([.. impl.Arguments.Read(phase)!.Zip(key)], pinned);
        return pinned;
    }

    /// <summary>The value <paramref name="impl"/> fixes for <paramref name="field"/> of <paramref name="trait"/>, read with its type parameters.</summary>
    private CkType Fixed(HirImpl impl, HirTrait trait, HirTypeParameter field) => impl.Values.Read(phase)![IndexOf(trait.Fields, field)];

    /// <summary>The place of <paramref name="field"/> among <paramref name="fields"/>, a trait's.</summary>
    private static int IndexOf(IReadOnlyList<HirTypeParameter> fields, HirTypeParameter field)
    {
        for (var index = 0; index < fields.Count; index++)
        {
            if (fields[index] == field)
            {
                return index;
            }
        }

        throw new InvalidOperationException($"compiler bug: the field `{field.Name.Text}` is no field of the trait that reads it");
    }

    public bool Implements(HirTrait trait, CkType at) => Impl(trait, at) is not null;

    /// <summary>
    /// The one impl method named <paramref name="method"/> that takes <paramref name="arity"/> parameters, of
    /// <paramref name="trait"/> or of any trait when it is null, whose leading parameters take <paramref name="takes"/>,
    /// or null when none does: a name may be declared at several arities, each its own method. Several are ambiguous,
    /// refused at <paramref name="name"/> of the node at <paramref name="at"/>. When none does but a method of that name
    /// and trait that would take <paramref name="takes"/> is left out, its signature or its impl refused, the call
    /// stops: it may have meant that one, whose refusal is reported already. When none does and <paramref name="takes"/>
    /// holds a newtype, the method its representation has answers, read at it, where the newtype inherits that
    /// method's trait.
    /// </summary>
    public ImplMethod? Method(HirTrait? trait, string method, int arity, IReadOnlyList<CkType> takes, HirSpan at, Token name) =>
        Method(candidate => trait is null || candidate == trait, method, arity, takes, at, name);

    /// <summary><see cref="Method"/> among the methods of the traits <paramref name="answers"/> admits.</summary>
    private ImplMethod? Method(Func<HirTrait, bool> answers, string method, int arity, IReadOnlyList<CkType> takes, HirSpan at, Token name)
    {
        var found = Found(answers, method, arity, takes);
        if (found.Count == 0 && _byMethod.GetValueOrDefault((method, arity))?.Leaves(answers, takes) == true)
        {
            throw new ReportedRefusal();
        }

        if (found.Count == 0)
        {
            return Inherited(answers, method, arity, takes, at, name);
        }

        if (found.Count == 1)
        {
            return new ImplMethod(new HeldImpl(found[0].Impl, Inheritance.None), found[0].Method);
        }

        var impls = found.Select(candidate => candidate.Impl.Written).Order(StringComparer.Ordinal).ToList();
        throw Refuse.At(sink, at, name, $"method `{method}` is ambiguous: declared by {string.Join(Separator, impls)}",
            $"Name the impl by its type to choose, as in `{impls[0]}::{method}(…)`.", ErrorCodes.AmbiguousMethod);
    }

    /// <summary>
    /// The method <see cref="Method"/> answers at the representation of the first newtype <paramref name="takes"/>
    /// holds, among the traits <paramref name="answers"/> admits that the newtype inherits, read at the newtype, or
    /// null: none answers there. A trait the newtype does not inherit is never searched, so it makes no call ambiguous.
    /// </summary>
    private ImplMethod? Inherited(Func<HirTrait, bool> answers, string method, int arity, IReadOnlyList<CkType> takes, HirSpan at, Token name)
    {
        if (Inheritance.Over(takes) is not { } step)
        {
            return null;
        }

        bool Derived(HirTrait trait) => answers(trait) && Inherits(trait, step.Outer);
        if (Method(Derived, method, arity, step.Down(takes), at, name) is not { Held: var held } answer)
        {
            return null;
        }

        return answer with { Held = held with { Inherited = step.Through(held.Inherited) } };
    }

    /// <summary>
    /// The arities, in order, at which an impl method is named <paramref name="method"/>, which a call at another is
    /// told.
    /// </summary>
    public IReadOnlyList<int> Arities(string method) => [.. _byMethod.Keys.Where(key => key.Method == method).Select(key => key.Arity).Order()];

    /// <summary>Every impl method named <paramref name="method"/> that takes <paramref name="arity"/> parameters, of any trait and any receiver.</summary>
    public IReadOnlyList<HirFn> Methods(string method, int arity) => [.. _byMethod.GetValueOrDefault((method, arity))?.All ?? []];

    /// <summary>Each impl method named <paramref name="method"/> of <paramref name="arity"/> parameters, of a trait <paramref name="answers"/> admits, whose leading parameters take <paramref name="takes"/>.</summary>
    private List<(HirImpl Impl, HirFn Method)> Found(Func<HirTrait, bool> answers, string method, int arity, IReadOnlyList<CkType> takes)
    {
        var found = new List<(HirImpl Impl, HirFn Method)>();
        foreach (var answer in _byMethod.GetValueOrDefault((method, arity))?.Taking(takes) ?? [])
        {
            if (answers(answer.Trait) && answer.Takes(takes, Admits))
            {
                found.Add((answer.Impl, answer.Method));
            }
        }

        return found;
    }

    /// <summary>
    /// Adds the key of <paramref name="impl"/>, the type arguments its head wrote, which no other impl holds: the trait
    /// holds at every type it covers. Its methods answer once <see cref="Hold"/> holds them to the trait, after every
    /// impl's key is in, since a signature may set a field an impl fixes, as `C&lt;size: n&gt;` does. An impl refused
    /// answers no method of its trait, as <see cref="LeaveClashed"/> says.
    /// </summary>
    public void Add(HirImpl impl)
    {
        var trait = TraitOf(impl);
        var key = impl.Arguments.Read(phase)!;
        var impls = _byTrait.TryGetValue(trait, out var held) ? held : _byTrait[trait] = new Impls();
        var generic = Impls.Generic(key);
        if (Clash(impl, trait, key, impls, generic) is { } refused)
        {
            _clashed.Add(impl);
            throw refused;
        }

        impls.Add(new Keyed(impl, key, generic));
    }

    /// <summary>
    /// Leaves out each method of every impl <see cref="Add"/> refused, at the types its trait's signatures take there,
    /// which are read once every key is in: a call it could have answered stops.
    /// </summary>
    public void LeaveClashed()
    {
        foreach (var impl in _clashed)
        {
            LeaveAll(impl, TraitOf(impl));
        }
    }

    /// <summary>
    /// Holds <paramref name="impl"/>, whose key <see cref="Add"/> added, to its trait, as <see cref="Unheld"/> says: a
    /// method of it then answers its trait's method of its name at every receiver its key covers. An impl refused answers
    /// no method of its trait, and <see cref="Impl"/> answers it nowhere.
    /// </summary>
    public void Hold(HirImpl impl, TypeResolver resolver)
    {
        var trait = TraitOf(impl);
        if (Unheld(impl, trait, resolver) is { } refused)
        {
            LeaveAll(impl, trait);
            _refused.Add(impl);
            throw refused;
        }

        foreach (var method in impl.Methods)
        {
            IReadOnlyList<CkType> parameters = [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase))];
            Named(method.Name.Text, parameters.Count).Add(Answer.Of(impl, trait, method, parameters));
        }
    }

    /// <summary>
    /// Whether a method of <paramref name="impl"/> takes or answers a type that was refused, reported where it was named.
    /// </summary>
    private bool SignatureRefused(HirImpl impl)
    {
        foreach (var method in impl.Methods)
        {
            if (method.Signature.Result.Read(phase).Refused())
            {
                return true;
            }

            foreach (var parameter in method.Signature.Parameters.Parameters)
            {
                if (parameter.Stored.Read(phase).Refused())
                {
                    return true;
                }
            }
        }

        return false;
    }

    /// <summary>
    /// Why <paramref name="impl"/> does not hold to <paramref name="trait"/>: its methods are not the trait's, as
    /// <see cref="ImplSignatures.Refusal"/> says, a method of it names a type that was refused, reported already, or a
    /// type it gives a type parameter the guard of the trait's `where` does not admit, as `Cut&lt;Point&gt;` where
    /// `Cut&lt;C&gt;` asks `C is Collection` and Point has no impl of it, which <paramref name="resolver"/> reads. Null
    /// when it holds.
    /// </summary>
    private ReportedRefusal? Unheld(HirImpl impl, HirTrait trait, TypeResolver resolver)
    {
        if (ImplSignatures.Unwritten(impl, trait, sink) is { } unwritten)
        {
            return unwritten;
        }

        if (SignatureRefused(impl))
        {
            return new ReportedRefusal();
        }

        if (trait == widen)
        {
            return Widening.Unheld(impl, trait, phase, sink);
        }

        if (trait == literal)
        {
            return LiteralDoors.Unheld(impl, trait, Before(trait, impl), decimals, rules, phase, sink);
        }

        if (ImplSignatures.Mismatch(impl, trait, phase, sink) is { } mismatch)
        {
            return mismatch;
        }

        var parameters = trait.Head.Generics?.Parameters ?? [];
        var key = impl.Arguments.Read(phase)!;
        foreach (var guard in trait.Where?.Guards ?? [])
        {
            var place = IndexOf(parameters, (HirTypeParameter)((TypeParameterSymbol)Refuse.Resolved(guard.Symbol.Value)).Declaration);
            var given = resolver.Gives(guard);
            var at = key[place];
            if (!Meets(given, at))
            {
                return Refuse.At(sink, impl.Trait.Span,
                    $"`{impl.Written}` gives `{guard.Name.Text}` the type {at}, and `{trait.Head.Name.Text}` takes `{guard.Name.Text}` as {given.Written}",
                    $"Implement `{trait.Head.Name.Text}` at a type that meets its `where`, or give {at} what the guard names.", ErrorCodes.Mismatch);
            }
        }

        return null;
    }

    /// <summary>Whether <paramref name="type"/> meets <paramref name="guard"/>: a type that has its traits, or a type parameter whose own guard gives them.</summary>
    private bool Meets(TypeGuard guard, CkType type)
    {
        if (type is TypeParameter passed)
        {
            return guard.Holds(passed.Guard, passed.Guard.Given([]));
        }

        return guard.Admits(type, this);
    }

    /// <summary>Leaves out every method of <paramref name="impl"/>, which was refused.</summary>
    private void LeaveAll(HirImpl impl, HirTrait trait)
    {
        foreach (var declared in trait.Methods)
        {
            Leave(impl, trait, declared);
        }
    }

    /// <summary>
    /// Why <paramref name="impl"/> may not hold <paramref name="key"/> among <paramref name="impls"/>, the impls of
    /// <paramref name="trait"/>: a bare type parameter, which would cover every type, or a key another impl holds or
    /// overlaps. Null when it may.
    /// </summary>
    private ReportedRefusal? Clash(HirImpl impl, HirTrait trait, IReadOnlyList<CkType> key, Impls impls, bool generic)
    {
        var name = trait.Head.Name.Text;
        var written = impl.Written;
        if (Blanket(key) is { } blanket)
        {
            return Refuse.At(sink, impl.Trait.Span,
                $"`{written}` is at the bare type parameter `{blanket}`, which would give `{name}` to every type: a blanket impl is not delivered",
                $"Implement `{name}` at named types, or at every instance of a generic type, as in `impl {name}<Option<{blanket}>>`.", ErrorCodes.NotDelivered);
        }

        if (impls.Clash(key, generic) is not ({ } earlier, var at))
        {
            return null;
        }

        var overlap = DataType.Applied(name, trait.Head.Generics?.Parameters ?? [], at);
        var already = $"`{written}` overlaps `{earlier.Impl.Written}` at `{overlap}`";
        if (Impls.Covers(earlier.Key, key) || Impls.Covers(key, earlier.Key))
        {
            already = $"`{written}` is already implemented";
        }

        if (generic && !earlier.Generic)
        {
            already = $"`{written}` covers `{earlier.Impl.Written}`, which is already implemented";
        }

        return Refuse.At(sink, impl.Trait.Span, $"{already}; one impl answers each trait at each type",
            "Remove this impl, or implement the trait at another type.", ErrorCodes.DuplicateImpl);
    }

    /// <summary>
    /// The bare type parameter of <paramref name="key"/> that no other part of it holds, which would give the trait to
    /// every type; null when there is none. `Queue&lt;Ring&lt;T, n&gt;, T&gt;` is no blanket: its ring pins its T.
    /// </summary>
    private static TypeParameter? Blanket(IReadOnlyList<CkType> key)
    {
        var held = key.Where(type => type is not TypeParameter).SelectMany(Substitution.Reaching).ToHashSet();
        foreach (var type in key)
        {
            if (type is TypeParameter { Value: null } bare && !held.Contains(bare))
            {
                return bare;
            }
        }

        return null;
    }

    /// <summary>Leaves out the method of <paramref name="impl"/> that answers <paramref name="declared"/>, at the types its trait declares it takes there.</summary>
    private void Leave(HirImpl impl, HirTrait trait, HirFn declared) =>
        Named(declared.Name.Text, declared.Signature.Parameters.Parameters.Count).Leave(trait, ImplSignatures.Takes(declared, impl, trait, phase));

    private Answers Named(string method, int arity) =>
        _byMethod.TryGetValue((method, arity), out var named) ? named : _byMethod[(method, arity)] = new Answers();

    /// <summary>An impl held under its trait, with its key, and whether the key holds a type parameter, which only <see cref="Impls.Covers"/> matches.</summary>
    private sealed record Keyed(HirImpl Impl, IReadOnlyList<CkType> Key, bool Generic);

    /// <summary>
    /// The impls of one trait in declaration order, a concrete key found by its types' own equality and a generic one by
    /// whether it covers the key. Two keys clash when some key is at both.
    /// </summary>
    private sealed class Impls
    {
        private readonly List<Keyed> _all = [];
        private readonly List<Keyed> _generic = [];
        private readonly Dictionary<IReadOnlyList<CkType>, Keyed> _concrete = new(KeyEquality.Instance);

        public IEnumerable<IReadOnlyList<CkType>> Keys => _all.Select(held => held.Key);

        public IEnumerable<(HirImpl Impl, IReadOnlyList<CkType> Key)> Declared => _all.Select(held => (held.Impl, held.Key));

        /// <summary>These impls in a list of their own, which a later add leaves as they are.</summary>
        public Impls Copy()
        {
            var copy = new Impls();
            foreach (var held in _all)
            {
                copy.Add(held);
            }

            return copy;
        }

        /// <summary>
        /// The key of each impl at which <paramref name="type"/> stands at some place, read at it: a generic key with its
        /// type parameters set so that the place is the type, as `Equals&lt;List&lt;T, size: n&gt;&gt;` at a
        /// `List&lt;Opaque, size: 2&gt;` is `Equals&lt;List&lt;Opaque, size: 2&gt;&gt;`. A bare type parameter is no
        /// place a type stands in.
        /// </summary>
        public IEnumerable<IReadOnlyList<CkType>> At(CkType type)
        {
            foreach (var held in _all)
            {
                for (var place = 0; place < held.Key.Count; place++)
                {
                    if (held.Key[place] is TypeParameter)
                    {
                        continue;
                    }

                    var pairs = held.Key.Select((part, at) => at == place ? (part, type) : (part, part)).ToList();
                    if (Substitution.Unified(pairs) is { } read)
                    {
                        yield return read;
                    }
                }
            }
        }

        /// <summary>The key of each impl added before <paramref name="impl"/>, in the order they were added.</summary>
        public IEnumerable<IReadOnlyList<CkType>> Before(HirImpl impl) => _all.TakeWhile(held => held.Impl != impl).Select(held => held.Key);

        public void Add(Keyed held)
        {
            _all.Add(held);
            if (held.Generic)
            {
                _generic.Add(held);
            }
            else
            {
                _concrete.Add(held.Key, held);
            }
        }

        /// <summary>Whether <paramref name="key"/> holds a type parameter, so it equals no concrete key.</summary>
        public static bool Generic(IReadOnlyList<CkType> key) => key.Any(Substitution.Holds);

        /// <summary>
        /// The impl held at <paramref name="key"/>. A concrete impl equal to it and a generic one covering it never both
        /// exist, since the later of them would clash with the earlier.
        /// </summary>
        public HirImpl? Held(IReadOnlyList<CkType> key, Func<TypeParameter, CkType, bool> admits) => Holding(key, admits)?.Impl;

        /// <summary>
        /// The earliest impl a new <paramref name="key"/> clashes with, and the key at both. A concrete key is at itself
        /// alone, so it is held or covered by a generic key; a generic key is compared with every key.
        /// </summary>
        public (Keyed Earlier, IReadOnlyList<CkType> At)? Clash(IReadOnlyList<CkType> key, bool generic)
        {
            if (!generic)
            {
                return Holding(key, null) is { } held ? (held, key) : null;
            }

            foreach (var held in _all)
            {
                if (Overlap(key, held.Key) is { } at)
                {
                    return (held, at);
                }
            }

            return null;
        }

        /// <summary>
        /// Whether the key <paramref name="general"/> covers <paramref name="key"/>: one type for each type parameter it
        /// reaches makes it the key, as `Option&lt;T&gt;` covers `Option&lt;i64&gt;`, and anything else is equal.
        /// </summary>
        public static bool Covers(IReadOnlyList<CkType> general, IReadOnlyList<CkType> key, Func<TypeParameter, CkType, bool>? admits = null) =>
            Paired(general, key) is { } pairs && Substitution.Covers(pairs, admits);

        /// <summary>
        /// The key <paramref name="key"/> and <paramref name="other"/> are both at, each impl's type parameters its own,
        /// or null when there is none: `Pair&lt;T, i64&gt;` and `Pair&lt;i64, U&gt;` are both at `Pair&lt;i64, i64&gt;`.
        /// </summary>
        public static IReadOnlyList<CkType>? Overlap(IReadOnlyList<CkType> key, IReadOnlyList<CkType> other)
        {
            if (Paired(key, other) is not { } pairs || Substitution.Unified(pairs) is not { } types)
            {
                return null;
            }

            return types;
        }

        private Keyed? Holding(IReadOnlyList<CkType> key, Func<TypeParameter, CkType, bool>? admits) =>
            (Generic(key) ? null : _concrete.GetValueOrDefault(key)) ?? _generic.FirstOrDefault(held => Covers(held.Key, key, admits));

        /// <summary>The types of <paramref name="first"/> and <paramref name="second"/> paired by place, or null when they differ in count.</summary>
        private static List<(CkType, CkType)>? Paired(IReadOnlyList<CkType> first, IReadOnlyList<CkType> second) =>
            first.Count == second.Count ? [.. first.Zip(second)] : null;
    }

    /// <summary>Two keys are equal when each part is equal by its own equality, a type by its types' equality.</summary>
    private sealed class KeyEquality : IEqualityComparer<IReadOnlyList<CkType>>
    {
        public static readonly KeyEquality Instance = new();

        public bool Equals(IReadOnlyList<CkType>? x, IReadOnlyList<CkType>? y) => x is not null && y is not null && x.SequenceEqual(y);

        public int GetHashCode(IReadOnlyList<CkType> key) => key.Aggregate(key.Count, (hash, part) => HashCode.Combine(hash, part));
    }

    /// <summary>
    /// The impl methods of one name: those whose first parameter is a concrete type by that type, and the rest, a
    /// method of a generic impl or one without a first parameter, apart; and the trait and the parameter types of each
    /// method of the name left out, which answers no call.
    /// </summary>
    private sealed class Answers
    {
        private readonly List<Answer> _all = [];
        private readonly List<Answer> _open = [];
        private readonly Dictionary<CkType, List<Answer>> _byFirst = [];
        private readonly List<(HirTrait Trait, IReadOnlyList<CkType> Parameters)> _left = [];

        /// <summary>These answers in lists of their own, which a later add leaves as they are.</summary>
        public Answers Copy()
        {
            var copy = new Answers();
            foreach (var answer in _all)
            {
                copy.Add(answer);
            }

            copy._left.AddRange(_left);
            return copy;
        }

        /// <summary>Leaves out a method of <paramref name="trait"/> that would take <paramref name="parameters"/>.</summary>
        public void Leave(HirTrait trait, IReadOnlyList<CkType> parameters) => _left.Add((trait, parameters));

        /// <summary>
        /// Whether a method of a trait <paramref name="answers"/> admits was left out whose leading parameters would take
        /// <paramref name="takes"/>, as <see cref="Answer.Takes"/> holds an answer.
        /// </summary>
        public bool Leaves(Func<HirTrait, bool> answers, IReadOnlyList<CkType> takes) =>
            _left.Any(left => answers(left.Trait) && Answer.Taking(left.Parameters, takes));

        /// <summary>Every method of the name, whatever it takes.</summary>
        public IEnumerable<HirFn> All => _all.Select(answer => answer.Method);

        public void Add(Answer answer)
        {
            _all.Add(answer);
            if (!answer.Generic && answer.Parameters is [var first, ..])
            {
                (_byFirst.TryGetValue(first, out var answers) ? answers : _byFirst[first] = []).Add(answer);
            }
            else
            {
                _open.Add(answer);
            }
        }

        /// <summary>The methods that may take <paramref name="takes"/>: a concrete one only at its first parameter's type.</summary>
        public IEnumerable<Answer> Taking(IReadOnlyList<CkType> takes) =>
            takes.Count == 0 ? _all : (_byFirst.GetValueOrDefault(takes[0]) ?? []).Concat(_open);
    }

    /// <summary>
    /// A method of an impl of <paramref name="Trait"/>, with the type of each of its parameters, as its signature's step
    /// wrote it, and whether any holds a type parameter, so that it takes every instance it covers.
    /// </summary>
    private sealed record Answer(HirImpl Impl, HirTrait Trait, HirFn Method, IReadOnlyList<CkType> Parameters, bool Generic)
    {
        public static Answer Of(HirImpl impl, HirTrait trait, HirFn method, IReadOnlyList<CkType> parameters) =>
            new(impl, trait, method, parameters, parameters.Any(Substitution.Holds));

        /// <summary>
        /// Whether the leading parameters take <paramref name="takes"/>, a method of a generic impl at any instance it
        /// covers, each type parameter one type across them all.
        /// </summary>
        public bool Takes(IReadOnlyList<CkType> takes, Func<TypeParameter, CkType, bool> admits) => Taking(Parameters, takes, admits);

        /// <summary>Whether the leading <paramref name="parameters"/> take <paramref name="takes"/>, each type parameter one type across them all.</summary>
        public static bool Taking(IReadOnlyList<CkType> parameters, IReadOnlyList<CkType> takes, Func<TypeParameter, CkType, bool>? admits = null) =>
            parameters.Count >= takes.Count && Substitution.Covers([.. parameters.Take(takes.Count).Zip(takes)], admits);
    }
}
