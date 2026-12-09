using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A `match` as the arm its subject takes, or as one test per arm but the last, each going on to its arm or to the next
/// test, and every arm going on to one join. The checker proves every match complete and refuses an arm after one that
/// binds every value, so the last arm runs untested where every test before it failed. A subject the checker knows takes
/// its arm here, and every other arm translates to nothing. The subject is evaluated once, before any test: a word, or
/// the place of a value stored in bytes, which each arm's bindings name where they lie. An arm's test is every compare
/// its pattern makes, left to right, outer before inner: one tag compare for each variant or side it names, at each
/// depth, and one compare for each literal; the first that fails goes on to the next arm's test. A `mut match xs[i]`
/// builds no Option: the slot's bit takes the arm, and its `Some` arm names the slot where it lies.
/// </summary>
public sealed class MatchTranslation(StoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// Runs the arm of <paramref name="match"/> its subject takes, handing its body to <paramref name="each"/>. Only the
    /// arms that are code in this instance lower, as <see cref="FunctionState.Arms"/> says: every arm but the last is
    /// tested in order, and the last is not, so the one arm of a known subject lowers without a test.
    /// </summary>
    public void Match(HirMatch match, Action<HirBlock> each)
    {
        if (match.Mut is not null)
        {
            Slot(match, each);
            return;
        }

        var subject = Subject(match.Subject);
        var arms = State.Arms(match);
        var tested = arms.Count > 1;
        Frame.Builder.Chain(arms.SkipLast(1), (arm, holds, fails) => Test(arm.Pattern, subject, holds, fails),
            arm => Arm(arm, subject, tested, each),
            () => Arm(arms[^1], subject, tested, each));
    }

    /// <summary>
    /// A `mut match xs[i]`, whose arms the checker holds to `Some(slot)` and `None`: the slot's bit takes the arm, and
    /// `slot` names the element where it lies, as a `mut for` names its element, so a write of it writes the slot. An
    /// arm that is no code in this instance lowers to nothing.
    /// </summary>
    private void Slot(HirMatch match, Action<HirBlock> each)
    {
        var arms = State.Arms(match);
        var filled = arms.FirstOrDefault(arm => arm.Slot is not null);
        var empty = arms.FirstOrDefault(arm => arm.Slot is null);
        stored.Lists.Matched((HirIndex)match.Subject,
            at =>
            {
                if (filled is not null)
                {
                    Frame.Builder.Arm(filled.Id);
                    Frame.BindAt(filled.Slot!, at);
                    each(filled.Body);
                }
            },
            () =>
            {
                if (empty is not null)
                {
                    Frame.Builder.Arm(empty.Id);
                    each(empty.Body);
                }
            });
    }

    /// <summary>The subject's value: a word, or where a value stored in bytes lies.</summary>
    private MatchSubject Subject(HirExpression subject)
    {
        var type = State.TypeOf(subject);
        return type.Scalar
            ? new(type, Frame.Body.Translate(subject), null)
            : new(type, null, stored.Place(subject));
    }

    /// <summary>
    /// The arm's bindings, then its body, in a block that starts the arm when the arm is one of the
    /// <paramref name="tested"/> arms the subject chooses between, marked as an arm the source writes. The one arm that
    /// lowers of a match the checker decides is no choice, and runs in the open block.
    /// </summary>
    private void Arm(HirMatchArm arm, MatchSubject subject, bool tested, Action<HirBlock> each)
    {
        if (tested)
        {
            Frame.Builder.Arm(arm.Id);
        }

        // The bindings alias the subject's place, which the subject read once before every test. The checker's
        // Writes.RequireNotMatched refuses an arm that writes a name that place reads, so it still names what was tested.
        arm.Pattern.Accept(new PatternBindings(this, stored, subject));
        each(arm.Body);
    }

    /// <summary>
    /// The test of <paramref name="pattern"/> on the subject, which ends the open block: each compare it makes, in
    /// order, goes on to the next when it holds, the last to <paramref name="holds"/>, and every one that fails to
    /// <paramref name="fails"/>. Only the last arm, which is never tested, may match every value, and a pattern of a type
    /// parameter is decided in its instance before any test.
    /// </summary>
    private void Test(HirPattern pattern, MatchSubject subject, MirBlockId holds, MirBlockId fails)
    {
        var compares = new List<Func<MirCompare>>();
        Compares(pattern, subject, compares);
        if (compares.Count == 0)
        {
            throw new InvalidOperationException("compiler bug: a pattern is tested, and it names no variant, no side and no literal");
        }

        for (var index = 0; index < compares.Count; index++)
        {
            var last = index == compares.Count - 1;
            var next = last ? holds : Frame.Builder.NewBlock();
            Frame.Builder.Seal(new MirBranch(compares[index](), next, fails));
            if (!last)
            {
                Frame.Builder.Start(next);
            }
        }
    }

    /// <summary>
    /// Each compare <paramref name="pattern"/> makes of the value <paramref name="at"/>, added to
    /// <paramref name="compares"/> in order: the tag of a variant or a side it names, then the compares of the patterns
    /// it holds; a literal its value; a record pattern only those of its fields' patterns. A binding and `_` make none.
    /// </summary>
    private void Compares(HirPattern pattern, MatchSubject at, List<Func<MirCompare>> compares)
    {
        if (pattern is HirLiteralPattern literal)
        {
            compares.Add(() => Literal(literal, at));
            return;
        }

        if (State.Variant(pattern) is { } variant)
        {
            compares.Add(() => stored.Data.Is(at.At!, variant.Type, negated: false));
        }
        else if (State.Side(pattern) is { } side)
        {
            compares.Add(() => stored.Data.Is(at.At!, (UnionType)at.Type, side, negated: false));
        }

        if (pattern is not HirVariantPattern holder)
        {
            return;
        }

        if (Held(holder, at) is { } held)
        {
            Parts(holder, held.Record, held.Place, part => Compares(part.Pattern, part.At, compares));
        }
    }

    /// <summary>The compare of the value <paramref name="at"/> with the number or the truth <paramref name="literal"/> names: a word is compared, and a value stored in bytes is loaded first.</summary>
    private MirCompare Literal(HirLiteralPattern literal, MatchSubject at)
    {
        var value = at.Value;
        if (value is null)
        {
            value = Frame.Temporary(at.Type, stored.Loaded(at.Type, at.At!));
        }

        return Frame.Compared(value, State.Matched(literal), negated: false);
    }

    /// <summary>
    /// The record whose parts <paramref name="pattern"/> holds of the value <paramref name="at"/>, and where it lies: the
    /// variant it names, the record side of a union it names, or the record the value is; null for a side that is no
    /// record, which holds no parts. A pattern that names none of these is a compiler bug.
    /// </summary>
    private (CheckedRecord Record, MirPlace Place)? Held(HirVariantPattern pattern, MatchSubject at)
    {
        if (State.Variant(pattern) is { } variant)
        {
            return (variant, stored.Data.Variant(at.At!, variant.Type));
        }

        if (State.Side(pattern) is { } side)
        {
            if (side is not RecordType sided)
            {
                return null;
            }

            return (State.RecordOf(sided), stored.Data.Side(at.At!, (UnionType)at.Type, side));
        }

        if (at.Type is RecordType plain)
        {
            return (State.RecordOf(plain), at.At!);
        }

        throw new InvalidOperationException("compiler bug: a variant pattern names no variant, no side and no record");
    }

    /// <summary>
    /// Hands <paramref name="each"/> every pattern <paramref name="pattern"/> holds, in order, with the part of
    /// <paramref name="record"/>, a variant or a record, at <paramref name="at"/> it matches: a field it names, or the
    /// one value of a variant written `Some&lt;T&gt;`.
    /// </summary>
    private void Parts(HirVariantPattern pattern, CheckedRecord record, MirPlace at, Action<(HirPattern Pattern, MatchSubject At)> each)
    {
        IReadOnlyList<HirPatternField> fields = pattern.Values?.Fields ?? [];
        foreach (var field in fields)
        {
            var (place, type) = stored.Frame.Field(at, record.Type, record.HoldsOneValue ? record.Fields[0].Name : field.Name!.Text);
            each((field.Pattern, new MatchSubject(type, null, place)));
        }
    }

    /// <summary>A value of <paramref name="Type"/> a pattern matches: its word <paramref name="Value"/>, or where it lies <paramref name="At"/>.</summary>
    private sealed record MatchSubject(CkType Type, MirOperand? Value, MirPlace? At);

    /// <summary>
    /// The names a pattern binds of the value <paramref name="at"/>. A word is read into a word of its own, and a value
    /// stored in bytes is named where it lies in the subject: `n: String` the subject, `sq: Square` and `n: Int` of a
    /// union its payload, `Circle { r }`, `Some(v)` or `NoPath { from }` of a union a field of the payload, and a pattern
    /// inside another the part it matches. A number, a bare variant, a side named bare and `_` bind nothing.
    /// </summary>
    private sealed class PatternBindings(MatchTranslation translation, StoredTranslation stored, MatchSubject at) : IHirPatternVisitor<bool>
    {
        private Frame Frame => stored.Frame;
        private FunctionState State => Frame.State;

        public bool VisitLiteral(HirLiteralPattern pattern) => true;

        public bool VisitCase(HirCasePattern pattern) => true;

        public bool VisitDiscard(HirDiscardPattern pattern) => true;

        public bool VisitBinding(HirBindingPattern pattern)
        {
            if (at.Value is { } value)
            {
                Frame.Assign(Frame.Bind(pattern, at.Type), value);
            }
            else if (State.Variant(pattern) is { } variant)
            {
                Name(pattern, variant.Type, stored.Data.Variant(at.At!, variant.Type));
            }
            else if (State.Side(pattern) is { } side)
            {
                Name(pattern, side, stored.Data.Side(at.At!, (UnionType)at.Type, side));
            }
            else
            {
                Name(pattern, at.Type, at.At!);
            }

            return true;
        }

        /// <summary>
        /// What the patterns of a variant's value or fields bind, of a record side's of a union, or of a record's. The
        /// checker resolves every other variant pattern to its variant.
        /// </summary>
        public bool VisitVariant(HirVariantPattern pattern)
        {
            if (translation.Held(pattern, at) is { } held)
            {
                translation.Parts(pattern, held.Record, held.Place, part => part.Pattern.Accept(new PatternBindings(translation, stored, part.At)));
            }

            return true;
        }

        /// <summary>
        /// The value of <paramref name="type"/> at <paramref name="place"/> as <paramref name="binding"/>: a word read
        /// into a word of its own, and a value stored in bytes named where it lies.
        /// </summary>
        private void Name(HirNode binding, CkType type, MirPlace place)
        {
            if (type.Scalar)
            {
                Frame.Assign(Frame.Bind(binding, type), stored.Loaded(type, place));
            }
            else
            {
                Frame.BindAt(binding, place);
            }
        }
    }
}
