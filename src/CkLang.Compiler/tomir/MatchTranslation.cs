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
    private FunctionState State => stored.State;

    /// <summary>
    /// Runs the arm of <paramref name="match"/> its subject takes, handing its body to <paramref name="each"/>. A subject
    /// of a type parameter is known in an instance, where it is its concrete type, and so is each arm's `where`. An arm
    /// with a `where` that only a test at run time could decide does not lower yet.
    /// </summary>
    public void Match(HirMatch match, Action<HirBlock> each)
    {
        var subject = Subject(match.Subject);
        if (State.Program.Picks(match, out var taken, subject.Type, State.Concrete))
        {
            Arm(taken!, subject, each);
            return;
        }

        if (match.Arms.FirstOrDefault(arm => arm.Where is not null) is { Where: { } where })
        {
            throw NotLowered.At(where.Span);
        }

        State.Builder.Chain(match.Arms.SkipLast(1), arm => Test(arm.Pattern, subject), arm => Arm(arm, subject, each),
            () => Arm(match.Arms[^1], subject, each));
    }

    /// <summary>The subject's value: a word, or where a value stored in bytes lies.</summary>
    private MatchSubject Subject(HirExpression subject)
    {
        var type = State.TypeOf(subject);
        return State.Layouts.IsScalar(type)
            ? new(type, State.Body.Translate(subject), null)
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
    /// Whether <paramref name="pattern"/> holds of the subject, a Bool in a temporary: a number its literal, and a
    /// variant the `is` test of its tag. Only the last arm, which is never tested, may match every value.
    /// </summary>
    private MirOperand Test(HirPattern pattern, MatchSubject subject)
    {
        if (State.Concrete(State.Program.Read(pattern.Variant)) is { } variant)
        {
            return stored.Data.Is(pattern.Span, subject.At!, variant.Type, negated: false);
        }

        if (pattern is not HirLiteralPattern literal)
        {
            throw NotLowered.At(pattern.Span);
        }

        return State.Compared(pattern.Span, State.Layouts.Stored(subject.Type), subject.Value!, literal.Literal.Known, negated: false);
    }

    /// <summary>A subject of <paramref name="Type"/>: its word <paramref name="Value"/>, or where it lies <paramref name="At"/>.</summary>
    private sealed record MatchSubject(CkType Type, MirOperand? Value, MirLocation? At);

    /// <summary>
    /// The names a pattern binds. A word is read into a word of its own, and a value stored in bytes is named where it
    /// lies in the subject: `n: Shape` the subject, `sq: Square` its payload, and `Circle { r }` or `Some(v)` a field
    /// of the payload. A number, a bare variant and `_` bind nothing.
    /// </summary>
    private sealed class PatternBindings(StoredTranslation stored, MatchSubject subject) : IHirPatternVisitor<bool>
    {
        private FunctionState State => stored.State;

        public bool VisitLiteral(HirLiteralPattern pattern) => true;

        public bool VisitCase(HirCasePattern pattern) => true;

        public bool VisitDiscard(HirDiscardPattern pattern) => true;

        public bool VisitBinding(HirBindingPattern pattern)
        {
            if (subject.Value is { } value)
            {
                State.Assign(State.Bind(pattern, pattern.Span, pattern.Name.Text, subject.Type), value);
            }
            else if (State.Concrete(State.Program.Read(pattern.Variant)) is { } variant)
            {
                Name(pattern, pattern.Name.Text, variant.Type, stored.Data.Variant(subject.At!, variant.Type));
            }
            else
            {
                Name(pattern, pattern.Name.Text, subject.Type, subject.At!);
            }

            return true;
        }

        /// <summary>A variant's values or fields; a path that names a type, as `Option&lt;i64&gt;` under `where T is Option`, binds nothing.</summary>
        public bool VisitVariant(HirVariantPattern pattern)
        {
            if (State.Concrete(State.Program.Read(pattern.Variant)) is not { } variant)
            {
                return true;
            }

            var payload = stored.Data.Variant(subject.At!, variant.Type);
            foreach (var value in pattern.Values?.Parameters ?? [])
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
        private void Name(HirNode binding, string name, CkType type, MirLocation at)
        {
            if (State.Layouts.IsScalar(type))
            {
                State.Assign(State.Bind(binding, binding.Span, name, type), stored.Load(binding.Span, type, at));
            }
            else
            {
                State.BindAt(binding, at);
            }
        }
    }
}
