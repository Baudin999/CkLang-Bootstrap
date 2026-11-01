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
/// the place of a value stored in bytes, which each arm's bindings name where they lie.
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
        var subject = Subject(match.Subject);
        var arms = State.Arms(match);
        Frame.Builder.Chain(arms.SkipLast(1), (arm, holds, fails) => Frame.Builder.Seal(new MirBranch(Test(arm.Pattern, subject), holds, fails)),
            arm => Arm(arm, subject, each),
            () => Arm(arms[^1], subject, each));
    }

    /// <summary>The subject's value: a word, or where a value stored in bytes lies.</summary>
    private MatchSubject Subject(HirExpression subject)
    {
        var type = State.TypeOf(subject);
        return type.Scalar
            ? new(type, Frame.Body.Translate(subject), null)
            : new(type, null, stored.Place(subject));
    }

    /// <summary>The arm's bindings, then its body.</summary>
    private void Arm(HirMatchArm arm, MatchSubject subject, Action<HirBlock> each)
    {
        // The bindings alias the subject's place, which the subject read once before every test. The checker's
        // Writes.RequireNotMatched refuses an arm that writes a name that place reads, so it still names what was tested.
        arm.Pattern.Accept(new PatternBindings(stored, subject));
        each(arm.Body);
    }

    /// <summary>
    /// Whether <paramref name="pattern"/> holds of the subject, the test its arm's branch jumps on: a literal its value,
    /// and a variant or a side of a union the test of its tag. Only the last arm, which is never tested, may match every
    /// value, and a pattern of a type parameter is decided in its instance before any test.
    /// </summary>
    private MirCompare Test(HirPattern pattern, MatchSubject subject)
    {
        if (State.Variant(pattern) is { } variant)
        {
            return stored.Data.Is(subject.At!, variant.Type, negated: false);
        }

        if (State.Side(pattern) is { } side)
        {
            return stored.Data.Is(subject.At!, (UnionType)subject.Type, side, negated: false);
        }

        if (pattern is not HirLiteralPattern literal)
        {
            throw new InvalidOperationException("compiler bug: a pattern is tested, and it is neither a variant nor a literal");
        }

        return Frame.Compared(subject.Value!, State.Matched(literal), negated: false);
    }

    /// <summary>A subject of <paramref name="Type"/>: its word <paramref name="Value"/>, or where it lies <paramref name="At"/>.</summary>
    private sealed record MatchSubject(CkType Type, MirOperand? Value, MirPlace? At);

    /// <summary>
    /// The names a pattern binds. A word is read into a word of its own, and a value stored in bytes is named where it
    /// lies in the subject: `n: String` the subject, `sq: Square` and `n: Int` of a union its payload, and
    /// `Circle { r }`, `Some(v)` or `NoPath { from }` of a union a field of the payload. A number, a bare variant, a side
    /// named bare and `_` bind nothing.
    /// </summary>
    private sealed class PatternBindings(StoredTranslation stored, MatchSubject subject) : IHirPatternVisitor<bool>
    {
        private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

        public bool VisitLiteral(HirLiteralPattern pattern) => true;

        public bool VisitCase(HirCasePattern pattern) => true;

        public bool VisitDiscard(HirDiscardPattern pattern) => true;

        public bool VisitBinding(HirBindingPattern pattern)
        {
            if (subject.Value is { } value)
            {
                Frame.Assign(Frame.Bind(pattern, subject.Type), value);
            }
            else if (State.Variant(pattern) is { } variant)
            {
                Name(pattern, variant.Type, stored.Data.Variant(subject.At!, variant.Type));
            }
            else if (State.Side(pattern) is { } side)
            {
                Name(pattern, side, stored.Data.Side(subject.At!, (UnionType)subject.Type, side));
            }
            else
            {
                Name(pattern, subject.Type, subject.At!);
            }

            return true;
        }

        /// <summary>
        /// A variant's values or fields; a path that names a type, as `Option&lt;i64&gt;` under `where T is Option`,
        /// binds nothing. The checker resolves every other variant pattern to its variant.
        /// </summary>
        public bool VisitVariant(HirVariantPattern pattern)
        {
            if (State.Side(pattern) is { } side)
            {
                if (side is RecordType record)
                {
                    Fields(pattern, State.RecordOf(record), stored.Data.Side(subject.At!, (UnionType)subject.Type, side));
                }

                return true;
            }

            if (State.Variant(pattern) is not { } variant)
            {
                return State.Narrows(pattern) ? true
                    : throw new InvalidOperationException("compiler bug: a variant pattern names no variant, no side, and narrows no type");
            }

            Fields(pattern, variant, stored.Data.Variant(subject.At!, variant.Type));
            return true;
        }

        /// <summary>
        /// Each value <paramref name="pattern"/> binds of <paramref name="record"/>, a variant or a record side of a union,
        /// at <paramref name="at"/>: a field it names, or the one value of a variant written `Some&lt;T&gt;`.
        /// </summary>
        private void Fields(HirVariantPattern pattern, CheckedRecord record, MirPlace at)
        {
            foreach (var value in (pattern.Values?.Parameters ?? []).Where(value => !value.Discarded))
            {
                var (place, type) = stored.Records.Field(at, record.Type, record.HoldsOneValue ? record.Fields[0].Name : value.Name.Text);
                Name(value, type, place);
            }
        }

        /// <summary>
        /// The value of <paramref name="type"/> at <paramref name="at"/> as <paramref name="binding"/>: a word read into a
        /// word of its own, and a value stored in bytes named where it lies.
        /// </summary>
        private void Name(HirNode binding, CkType type, MirPlace at)
        {
            if (type.Scalar)
            {
                Frame.Assign(Frame.Bind(binding, type), stored.Loaded(type, at));
            }
            else
            {
                Frame.BindAt(binding, at);
            }
        }
    }
}
