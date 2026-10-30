using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A `match` as one test per arm but the last, each going on to its arm or to the next test, and every arm going on to
/// one join. The checker proves every match complete and refuses an arm after one that binds every value, so the last
/// arm runs untested where every test before it failed. Every arm the program wrote is tested at run time, whatever the
/// checker knows of the subject; only a match on a type parameter, which each instance decides, runs its one arm
/// untested. The subject is evaluated once, before any test: a word, or the place of a value stored in bytes, which
/// each arm's bindings name where they lie.
/// </summary>
public sealed class MatchTranslation(StoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// Runs the arm of <paramref name="match"/> its subject takes, handing its body to <paramref name="each"/>. A subject
    /// of a type parameter is its concrete type in an instance, which takes one arm. Otherwise the arms that run in this
    /// instance are tested, each `where` on a type parameter decided there: an arm whose test fails is no code of the
    /// instance, and neither is one after it that it covers where the test holds.
    /// </summary>
    public void Match(HirMatch match, Action<HirBlock> each)
    {
        var subject = Subject(match.Subject);
        if (State.Taken(match) is { } taken)
        {
            Arm(taken, subject, each);
            return;
        }

        var arms = match.Arms.Where(arm => State.Runs(arm.Body)).ToList();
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
    /// Whether <paramref name="pattern"/> holds of the subject, the test its arm's branch jumps on: a number its literal,
    /// and a variant the `is` test of its tag. Only the last arm, which is never tested, may match every value, and a
    /// pattern of a type parameter is decided in its instance before any test.
    /// </summary>
    private MirCompare Test(HirPattern pattern, MatchSubject subject)
    {
        if (State.Variant(pattern) is { } variant)
        {
            return stored.Data.Is(subject.At!, variant.Type, negated: false);
        }

        if (pattern is not HirLiteralPattern literal)
        {
            throw new InvalidOperationException("compiler bug: a pattern is tested, and it is neither a variant nor a number");
        }

        return Frame.Compared(subject.Value!, literal.Literal.Known, negated: false);
    }

    /// <summary>A subject of <paramref name="Type"/>: its word <paramref name="Value"/>, or where it lies <paramref name="At"/>.</summary>
    private sealed record MatchSubject(CkType Type, MirOperand? Value, MirPlace? At);

    /// <summary>
    /// The names a pattern binds. A word is read into a word of its own, and a value stored in bytes is named where it
    /// lies in the subject: `n: Shape` the subject, `sq: Square` its payload, and `Circle { r }` or `Some(v)` a field
    /// of the payload. A number, a bare variant and `_` bind nothing.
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
                Frame.Assign(Frame.Bind(pattern, pattern.Name.Text, subject.Type), value);
            }
            else if (State.Variant(pattern) is { } variant)
            {
                Name(pattern, pattern.Name.Text, variant.Type, stored.Data.Variant(subject.At!, variant.Type));
            }
            else
            {
                Name(pattern, pattern.Name.Text, subject.Type, subject.At!);
            }

            return true;
        }

        /// <summary>
        /// A variant's values or fields; a path that names a type, as `Option&lt;i64&gt;` under `where T is Option`,
        /// binds nothing. The checker resolves every other variant pattern to its variant.
        /// </summary>
        public bool VisitVariant(HirVariantPattern pattern)
        {
            if (State.Variant(pattern) is not { } variant)
            {
                return State.Narrows(pattern) ? true
                    : throw new InvalidOperationException("compiler bug: a variant pattern names no variant and narrows no type");
            }

            var payload = stored.Data.Variant(subject.At!, variant.Type);
            foreach (var value in (pattern.Values?.Parameters ?? []).Where(value => !value.Discarded))
            {
                var (at, type) = stored.Records.Field(payload, variant.Type, variant.HoldsOneValue ? variant.Fields[0].Name : value.Name.Text);
                Name(value, value.Name.Text, type, at);
            }

            return true;
        }

        /// <summary>
        /// The value of <paramref name="type"/> at <paramref name="at"/> as <paramref name="binding"/>: a word read into a
        /// word of its own, and a value stored in bytes named where it lies.
        /// </summary>
        private void Name(HirNode binding, string name, CkType type, MirPlace at)
        {
            if (type.Scalar)
            {
                Frame.Assign(Frame.Bind(binding, name, type), stored.Loaded(type, at));
            }
            else
            {
                Frame.BindAt(binding, at);
            }
        }
    }
}
