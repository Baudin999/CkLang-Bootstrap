using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Why a value of one type does not convert into another: what the refusal says, the help that mends it, null where
/// the one who words it knows the help better, and its error code.
/// </summary>
public sealed record Refusal(string Message, string? Help, string Code);

/// <summary>
/// The instance of a type's `widen` that a conversion calls: <see cref="Method"/> of <see cref="Impl"/>, the impl of
/// `Widen` at the type the value is of, at <see cref="Types"/>, one per type parameter of the method, the impl's then
/// its own, as `widen` of `impl Widen&lt;Decimal&lt;places: p&gt;&gt;` at 1 and 3 turns a `Decimal&lt;places: 1&gt;`
/// into a `Decimal&lt;places: 3&gt;`.
/// </summary>
public sealed record Widener(HirImpl Impl, HirFn Method, IReadOnlyList<CkType> Types);

/// <summary>
/// The one rule by which a value of one type converts into another and loses nothing, which the checker holds
/// `::&lt;T&gt;` to and the lowering follows part by part. A number converts into an integer or a float type that holds
/// every value of it exactly: i16 into i64, i16 and f32 into f32 and f64. Any other pair of number types loses
/// information one way, as a float into an integer, f64 into f32 or i32 into f32, so a named conversion says how it
/// rounds. A union converts into a union by its sides: a side that is a side of the target stays it, and any other goes
/// to the one side of the target it converts into, so `String&lt;size: 3&gt; or Int` converts into `String&lt;size:
/// 8&gt; or Int`; a side that converts into two sides of the target has no one place there, and a side that converts
/// into none would be lost. A value that is no union converts into a union as the one side it is. A list, a string
/// among them, takes a bound at least its own, and its elements follow this rule. A value converts into another
/// instance of its type as the type says through the stdlib's trait `Widen` where it has an impl of it, its own or the
/// one a newtype derives from its representation, whose `widen` the conversion calls, as a `Decimal&lt;places: 1&gt;`
/// converts into a `Decimal&lt;places: 3&gt;` with its units, 15 for 1.5, turned into 1500. Else a record converts
/// field by field, a data type variant by variant and field by field, and a newtype by its representation, unless its
/// representation would widen through a `widen`, which a newtype does only when it derives `Widen`. Two
/// instances whose every part is the same type differ in a number no part holds, whose encoding only the type knows, so
/// a type with no `widen` that answers the other does not convert in such a number. The compiler knows the trait by its
/// name, and no type by its name.
/// </summary>
public sealed class Widening(RecordSet records, TraitRoster roster, HirTrait? widen, HirPhase phase)
{
    /// <summary>The name of the one method of `Widen`, which a conversion calls.</summary>
    private const string MethodName = "widen";

    /// <summary>The help of a coercion that would lose information.</summary>
    public const string LossyHelp =
        "`::<T>` converts only where every value is kept exactly; a conversion that rounds is a named function, which says how it rounds.";

    /// <summary>Whether a value of <paramref name="from"/> converts into <paramref name="into"/> and loses nothing.</summary>
    public bool Fits(CkType from, CkType into) => Convert(from, into, string.Empty).Refusal is null;

    /// <summary>
    /// The side of <paramref name="union"/> that <paramref name="side"/>, a side of the union it converts from, goes to.
    /// The checker let the coercion through, so there is one.
    /// </summary>
    public CkType SideOf(UnionType union, CkType side) => Targets(union, side, null, string.Empty).Single();

    /// <summary>
    /// The sides of <paramref name="union"/> that <paramref name="side"/> converts into: the same side alone where the
    /// union has it, else every side it fits. One is its place; none would lose it, and two leave it no one place.
    /// </summary>
    private List<CkType> Targets(UnionType union, CkType side, string? field, string converted)
    {
        if (union.Sides.Contains(side))
        {
            return [side];
        }

        return [.. union.Sides.Where(target => Convert(side, target, field, converted, []) is null)];
    }

    /// <summary>
    /// Why the `widen` of <paramref name="impl"/>, an impl of <paramref name="widen"/>, the stdlib's `Widen`, which
    /// writes it once, does not answer the trait's: T is the type the impl's head gives, and the head names the part
    /// that widens, the one it leaves open, as `places` of `Widen&lt;Decimal&lt;places: p&gt;&gt;`, by a type parameter
    /// of the impl's own that T takes there alone. `widen` declares one type parameter of its own, q, of the kind that
    /// part has, takes T and answers T with that part set to q, every other part as it is. Null when it holds.
    /// </summary>
    public static ReportedRefusal? Unheld(HirImpl impl, HirTrait widen, HirPhase phase, ErrorSink sink)
    {
        var declared = widen.Methods.Single();
        var answer = ImplSignatures.Answer(impl, declared);
        var head = impl.Arguments.Read(phase)![0];
        if (Opened(impl, head) is not { } open)
        {
            return Refuse.At(sink, impl.Trait.Span,
                $"`{impl.Written}` names no part that widens: its head names by name the one part of {head} its `{MethodName}` sets, given a type parameter of the impl",
                $"Name the part that widens in the head, as `impl {LanguageNames.Widen}<Decimal<places: p>>`.", ErrorCodes.WidenImpl);
        }

        if (Own(declared, answer, phase) is not { } q || q.Value != open.Kind)
        {
            return Refuse.At(sink, answer.Span, answer.Name,
                $"`{impl.Written}::{MethodName}` declares no one value parameter of its own of the kind of `{open.Name}`, {open.Kind}, which it sets",
                $"Declare `{MethodName}<q: {open.Kind}>`: q is the value `{open.Name}` takes in the type it answers.", ErrorCodes.WidenImpl);
        }

        var wanted = Set(head, open.Place, q);
        var taken = Refuse.Usable(answer.Signature.Parameters.Parameters[0].Stored.Read(phase));
        var answered = Refuse.Usable(answer.Signature.Result.Read(phase));
        if (taken == head && Same(answered, wanted))
        {
            return null;
        }

        return Refuse.At(sink, answer.Span, answer.Name,
            $"`{impl.Written}::{MethodName}` is `({taken}) -> {answered}`, but `{LanguageNames.Widen}` declares it as `({head}) -> {wanted}`: T with `{open.Name}` set to q",
            $"`{MethodName}` takes T and answers it with the part that widens set to q, and every other part as it is.", ErrorCodes.WidenImpl);
    }

    /// <summary>
    /// The one type parameter of its own <paramref name="answer"/>, the `widen` of an impl, declares where
    /// <paramref name="declared"/>, the trait's, declares one, when it is a value parameter; else null.
    /// </summary>
    private static TypeParameter? Own(HirFn declared, HirFn answer, HirPhase phase)
    {
        if (ImplSignatures.OwnPlaces(declared, answer) is not [var place])
        {
            return null;
        }

        if (answer.Generics.Read(phase)![place] is not TypeParameter { Value: not null } own)
        {
            return null;
        }

        return own;
    }

    /// <summary>
    /// The part that widens of <paramref name="head"/>, the type the head of <paramref name="impl"/> gives `Widen`: the
    /// one part its head names, written by name, whose value is a type parameter of the impl that
    /// <paramref name="head"/> takes at that place alone, with its place and its kind. Null where none is or several are.
    /// </summary>
    private static (string Name, int Place, CkType Kind)? Opened(HirImpl impl, CkType head)
    {
        if (impl.Trait is not HirNamedType { Arguments: [HirNamedType written] } || Arguments(head) is not { } arguments)
        {
            return null;
        }

        var open = new List<(string Name, int Place, CkType Kind)>();
        foreach (var part in (written.Arguments ?? []).OfType<HirPart>())
        {
            if (part.Value is not HirNamedType { Arguments: null } value)
            {
                continue;
            }

            var places = new List<int>();
            for (var index = 0; index < arguments.Count; index++)
            {
                if (Given(arguments[index], impl, value.Name.Text))
                {
                    places.Add(index);
                }
            }

            if (places is [var place] && arguments[place] is TypeParameter { Value: { } kind })
            {
                open.Add((part.Name.Text, place, kind));
            }
        }

        if (open is not [var one])
        {
            return null;
        }

        return one;
    }

    /// <summary>Whether <paramref name="argument"/> is the value parameter of <paramref name="impl"/> named <paramref name="name"/>.</summary>
    private static bool Given(CkType argument, HirImpl impl, string name) =>
        argument is TypeParameter { Value: not null } given && given.Owner == impl && given.Name == name;

    /// <summary>The arguments of <paramref name="type"/>, an instance of a newtype, a record or a data type; null for any other type.</summary>
    private static IReadOnlyList<CkType>? Arguments(CkType type) => type switch
    {
        DistinctType newtype => newtype.Arguments,
        IDeclaredType declared => declared.Arguments,
        _ => null,
    };

    /// <summary><paramref name="head"/>, an instance of a newtype, a record or a data type, with <paramref name="value"/> at <paramref name="place"/> among its arguments.</summary>
    private static Instance Set(CkType head, int place, CkType value)
    {
        var arguments = Arguments(head)!;
        IReadOnlyList<CkType> set = [.. arguments.Select((argument, index) => index == place ? value : argument)];
        return new Instance(head, set);
    }

    /// <summary>Whether <paramref name="type"/> is <paramref name="wanted"/>: an instance of its declaration, at its arguments.</summary>
    private static bool Same(CkType type, Instance wanted)
    {
        if (!Instances(type, wanted.Of))
        {
            return false;
        }

        return Arguments(type)!.SequenceEqual(wanted.Arguments);
    }

    /// <summary>
    /// The instance of the declaration <see cref="Of"/>, an instance of a newtype, a record or a data type, is of, at
    /// <see cref="Arguments"/>, spelled as a type is.
    /// </summary>
    private sealed record Instance(CkType Of, IReadOnlyList<CkType> Arguments)
    {
        public override string ToString()
        {
            var (name, parts) = Head(Of);
            return TypeSpelling.Applied(name, parts, [.. Arguments.Select(argument => argument.ToString())]);
        }

        /// <summary>The name of the declaration <paramref name="type"/> is an instance of, and the part each of its arguments gives.</summary>
        private static (string Name, IReadOnlyList<string?> Parts) Head(CkType type) => type switch
        {
            DistinctType newtype => (newtype.Name, newtype.Parts),
            IDeclaredType declared => (declared.Declared, declared.Parts),
            _ => throw new InvalidOperationException($"compiler bug: `{type}` is no instance of a newtype, a record or a data type"),
        };
    }

    /// <summary>
    /// The `widen` a value of <paramref name="from"/> calls as it converts into <paramref name="into"/>, another
    /// instance of its type, where the type says how through `Widen`: the one of the impl of `Widen` at
    /// <paramref name="from"/>, its own or the one it derives from its representation, at the instance whose answer is
    /// <paramref name="into"/>, as a `Price&lt;1&gt;` of `newtype Price&lt;p: Size&gt; = Decimal&lt;places: p&gt;
    /// derive(Widen)` widens into a `Price&lt;3&gt;` through the `widen` of its Decimal. Null where they are no such
    /// pair, the stdlib declares no `Widen`, the type has no impl of it, or its `widen` answers no
    /// <paramref name="into"/>.
    /// </summary>
    public Widener? Encoding(CkType from, CkType into)
    {
        if (from == into || !Instances(from, into) || widen is null)
        {
            return null;
        }

        if (roster.Impl(widen, from) is not { } held)
        {
            return null;
        }

        var impl = held.Impl;
        var method = impl.Methods.Single();
        var taken = Refuse.Usable(method.Signature.Parameters.Parameters[0].Stored.Read(phase));
        var answered = Refuse.Usable(method.Signature.Result.Read(phase));
        var pinned = new CkType?[method.Generics.Read(phase)!.Count];
        Substitution.Pin([(taken, held.Inherited.Down(from)), (answered, held.Inherited.Down(into))], pinned);
        if (pinned.Any(type => type is null))
        {
            return null;
        }

        IReadOnlyList<CkType> types = [.. pinned.Select(type => Substitution.Spelled(type!))];
        if (held.Inherited.Read(Substitution.Of(answered, method, types)) != into)
        {
            return null;
        }

        return new Widener(impl, method, types);
    }

    /// <summary>
    /// What a value of <paramref name="from"/> converting into <paramref name="into"/> does: why it is refused, or each
    /// instance of a type's `widen` it calls. <paramref name="converted"/> is the value as written, which a help names.
    /// </summary>
    public Conversion Convert(CkType from, CkType into, string converted)
    {
        var calls = new List<Widener>();
        var refusal = Convert(from, into, null, converted, calls);
        return new Conversion(refusal, calls);
    }

    /// <summary>A conversion: its <see cref="Refusal"/>, null where it converts, and each `widen` it calls where it does.</summary>
    public sealed record Conversion(Refusal? Refusal, IReadOnlyList<Widener> Calls);

    /// <summary>
    /// Converts a value of <paramref name="from"/> into <paramref name="into"/>: why it does not, null where it does.
    /// <paramref name="field"/> names the part <paramref name="from"/> is, null for the value itself; a refusal names it.
    /// <paramref name="converted"/> is the value as written, which a help names. Each instance of a type's `widen` the
    /// conversion calls, its value's own or its parts', is added to <paramref name="calls"/>.
    /// </summary>
    private Refusal? Convert(CkType from, CkType into, string? field, string converted, List<Widener> calls)
    {
        if (from == into)
        {
            return null;
        }

        if (from is ListType list && into is ListType wider)
        {
            return Rebound(list, wider, field, converted, calls);
        }

        if (from is IntegerType or FloatType && into is IntegerType or FloatType)
        {
            return Number(from, into, field);
        }

        if (into is UnionType union)
        {
            return Joined(from, union, field, converted, calls);
        }

        if (!Instances(from, into))
        {
            return Unconverted(from, into, field);
        }

        if (Encoding(from, into) is { } widener)
        {
            calls.Add(widener);
            return null;
        }

        if (Underived(from, into, field) is { } underived)
        {
            return underived;
        }

        var parts = Parts(from, into);
        if (parts.All(part => part.From == part.Into))
        {
            return Unencoded(from, into, field);
        }

        foreach (var part in parts)
        {
            if (Convert(part.From, part.Into, Path(field, part.Name), converted, calls) is { } refusal)
            {
                return refusal;
            }
        }

        return null;
    }

    /// <summary>
    /// A value of <paramref name="from"/>, the part <paramref name="field"/> names, that converts into
    /// <paramref name="into"/> by no rule. The help is null for the value itself, which the checker words as the value
    /// is written.
    /// </summary>
    private static Refusal Unconverted(CkType from, CkType into, string? field)
    {
        var message = $"{Named(field)} {from}, which does not convert into {into}";
        if (field is null)
        {
            return new Refusal(message, null, ErrorCodes.Mismatch);
        }

        return new Refusal(message, "A part converts as a value does: into a number type or a union that holds all of it, or into another instance of its type.",
            ErrorCodes.Mismatch);
    }

    /// <summary>
    /// A number of <paramref name="from"/>, the part <paramref name="field"/> names, converts into the number type
    /// <paramref name="into"/> when that type holds its every value exactly; else it is refused as lossy.
    /// </summary>
    private static Refusal? Number(CkType from, CkType into, string? field)
    {
        if (into is FloatType real && real.HoldsAll(from))
        {
            return null;
        }

        if (from is IntegerType part && into is IntegerType whole && whole.HoldsAll(part))
        {
            return null;
        }

        var lost = (from, into) switch
        {
            (IntegerType wide, FloatType holder) =>
                $"{into} holds every integer exactly only within 2^{holder.Format.Precision} of zero, and {from} reaches {wide.Max}",
            (FloatType wider, FloatType narrower) =>
                $"{into} holds {narrower.Format.Precision} significant bits and a narrower range, where {from} holds {wider.Format.Precision}",
            (IntegerType wide, IntegerType narrow) =>
                $"{into} holds {narrow.Min} to {narrow.Max}, and {from} holds {wide.Min} to {wide.Max}",
            _ => "an integer holds no fraction, no NaN and no infinity",
        };
        return new Refusal($"{Named(field)} {from}, which `::<{into.Source}>` does not convert: {lost}", LossyHelp, ErrorCodes.LossyCoercion);
    }

    /// <summary>
    /// The refusal of a value of <paramref name="from"/>, the part <paramref name="field"/> names, that would convert into
    /// <paramref name="into"/>, another instance of its type in a number no part of it holds, where the type says no
    /// `widen` that answers it: that number says what the value means.
    /// </summary>
    private Refusal Unencoded(CkType from, CkType into, string? field) =>
        new($"{Named(field)} {from}, which does not convert into {into}: no part of it holds the number they differ in, and {Unwidened(from, into)}",
            $"A number no field and no list holds is encoded as the type says: implement `{LanguageNames.Widen}` for it to say how its value is kept there, or convert it by a named function.",
            ErrorCodes.Mismatch);

    /// <summary>
    /// The refusal of <paramref name="from"/>, an instance of a newtype that derives no `Widen`, converting into
    /// <paramref name="into"/>, another instance, where its representation widens through a `widen`: a newtype widens
    /// through its representation's `Widen` only when it derives it. Null for any other pair.
    /// </summary>
    private Refusal? Underived(CkType from, CkType into, string? field)
    {
        if (from is not DistinctType newtype || into is not DistinctType wider)
        {
            return null;
        }

        if (Encoding(newtype.Representation, wider.Representation) is null)
        {
            return null;
        }

        return new Refusal($"{Named(field)} {from}, which does not widen into {into}: `{newtype.Name}` derives no `{LanguageNames.Widen}` of its representation",
            $"Derive `{LanguageNames.Widen}` after the representation, as in `newtype {newtype.Name} = … derive({LanguageNames.Widen})`, to widen as {newtype.Representation} does.",
            ErrorCodes.WidenUnderived);
    }

    /// <summary>Why no `widen` converts a value of <paramref name="from"/> into <paramref name="into"/>.</summary>
    private string Unwidened(CkType from, CkType into)
    {
        if (widen is null)
        {
            return $"the stdlib declares no `{LanguageNames.Widen}`";
        }

        if (roster.Impl(widen, from) is null)
        {
            return $"{from} has no impl of `{LanguageNames.Widen}`";
        }

        return $"the `{MethodName}` of {from} answers no {into}";
    }

    /// <summary>
    /// Whether a value of <paramref name="from"/>, the part <paramref name="field"/> names, converts into
    /// <paramref name="union"/> and loses nothing. Each side of it, or the value itself when it is no union, goes to a
    /// side of <paramref name="union"/>: the same side where the union has it, else the one side it converts into. A
    /// side that converts into two is refused as ambiguous, and a side that converts into none would be lost.
    /// </summary>
    private Refusal? Joined(CkType from, UnionType union, string? field, string converted, List<Widener> calls)
    {
        var sides = from is UnionType smaller ? smaller.Sides : [from];
        var lost = new List<CkType>();
        foreach (var side in sides)
        {
            var targets = Targets(union, side, field, converted);
            if (targets.Count > 1)
            {
                return Ambiguous(from, side, targets, union, field);
            }

            if (targets.Count == 0)
            {
                lost.Add(side);
                continue;
            }

            Convert(side, targets[0], field, converted, calls);
        }

        if (lost.Count == 0)
        {
            return null;
        }

        if (from is not UnionType)
        {
            return Unconverted(from, union, field);
        }

        return new Refusal($"{Named(field)} `{from}`, and `{union}` has no side {string.Join(", ", lost)}, which `::<T>` would lose",
            "A coercion loses nothing; match the union and answer each side as the larger union holds it.", ErrorCodes.Mismatch);
    }

    /// <summary>The refusal of <paramref name="side"/>, a side of <paramref name="from"/>, which converts into each of <paramref name="targets"/> of <paramref name="union"/> and so has no one place there.</summary>
    private static Refusal Ambiguous(CkType from, CkType side, List<CkType> targets, UnionType union, string? field)
    {
        var both = string.Join(" and ", targets.Select(target => $"`{target}`"));
        var help = "A side takes one place in the larger union; write the conversion of that side by hand, or name the union without one of them.";
        if (from is UnionType)
        {
            return new Refusal($"{Named(field)} `{from}`, whose side `{side}` converts into {both}, both sides of `{union}`", help, ErrorCodes.UnionSideAmbiguous);
        }

        return new Refusal($"{Named(field)} `{from}`, which converts into {both}, both sides of `{union}`", help, ErrorCodes.UnionSideAmbiguous);
    }

    /// <summary>
    /// Whether <paramref name="from"/> and <paramref name="into"/> are two instances of one record, one data type or one
    /// newtype, which may differ in the numbers they take.
    /// </summary>
    private static bool Instances(CkType from, CkType into) => (from, into) switch
    {
        (RecordType { Union: null } record, RecordType { Union: null } wider) => record.Declared == wider.Declared,
        (DataType data, DataType wider) => data.Declared == wider.Declared,
        (DistinctType newtype, DistinctType wider) => newtype.Name == wider.Name,
        _ => false,
    };

    /// <summary>
    /// The parts of <paramref name="from"/> beside those of <paramref name="into"/>, another instance of the same record,
    /// data type or newtype: each field of a record, each field of each variant of a data type, named through its
    /// variant, and the representation of a newtype, which has no name of its own.
    /// </summary>
    private List<(string Name, CkType From, CkType Into)> Parts(CkType from, CkType into)
    {
        var parts = new List<(string Name, CkType From, CkType Into)>();
        if (from is DistinctType newtype && into is DistinctType wider)
        {
            parts.Add((string.Empty, newtype.Representation, wider.Representation));
            return parts;
        }

        if (records.DataOf(from) is { } data && records.DataOf(into) is { } widerData)
        {
            foreach (var (variant, widerVariant) in data.Variants.Zip(widerData.Variants))
            {
                AddFields(parts, variant, widerVariant, $"{variant.Name}.");
            }

            return parts;
        }

        AddFields(parts, records.Find((RecordType)from), records.Find((RecordType)into), string.Empty);
        return parts;
    }

    /// <summary>Each field of <paramref name="record"/> beside the same field of <paramref name="wider"/>, named after <paramref name="prefix"/>, added to <paramref name="parts"/>.</summary>
    private static void AddFields(List<(string Name, CkType From, CkType Into)> parts, CheckedRecord record, CheckedRecord wider, string prefix)
    {
        foreach (var (field, widerField) in record.Fields.Zip(wider.Fields))
        {
            parts.Add(($"{prefix}{field.Name}", field.Type, widerField.Type));
        }
    }

    /// <summary>
    /// The name of the part <paramref name="part"/> names inside the part <paramref name="field"/> names, null for the
    /// value itself. A newtype's representation has no name, so it is named as the newtype is.
    /// </summary>
    private static string? Path(string? field, string part)
    {
        if (part.Length == 0)
        {
            return field;
        }

        if (field is null)
        {
            return part;
        }

        return $"{field}.{part}";
    }

    /// <summary>How a refusal opens on the part <paramref name="field"/> names, or on the value itself when it is null.</summary>
    private static string Named(string? field) => field is null ? "this is" : $"the part `{field}` is";

    /// <summary>
    /// A list or a string, the value itself or the part <paramref name="field"/> names, converts into another bound when
    /// it loses nothing: the bound of <paramref name="into"/> is at least the bound of <paramref name="from"/>, and its
    /// elements, each the part `[i]` of it, follow the rule. A smaller bound would drop slots, which only a named
    /// conversion does.
    /// </summary>
    private Refusal? Rebound(ListType from, ListType into, string? field, string converted, List<Widener> calls)
    {
        if (ValueArgument.Holds(into.Capacity!, from.Capacity!))
        {
            return Convert(from.Element, into.Element, $"{field}[i]", converted, calls);
        }

        var holder = field is null ? $"this {from}" : $"the part `{field}`, a {from},";
        var message = from.Known is not null && into.Known is not null
            ? $"{holder} has {from.Capacity} slots, more than the {into.Capacity} of {into}"
            : $"{holder} has {from.Capacity} slots, which the {into.Capacity} of {into} holds only in the instances where {into.Capacity} is at least {from.Capacity}";
        var help = field is null
            ? $"`::<T>` loses nothing; keep what fits with the named conversion `slice`, as `{converted}.slice(0, {into.Capacity})`."
            : $"`::<T>` loses nothing; keep what fits of `{field}` with the named conversion `slice` before the coercion.";
        return new Refusal(message, help, ErrorCodes.OverMeasure);
    }
}
