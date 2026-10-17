using CkLang.Compiler.Foundation;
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

    private MirFunctionBuilder Builder => State.Builder;

    /// <summary>Runs the arm of <paramref name="match"/> its subject takes, handing its body to <paramref name="each"/>.</summary>
    public void Match(HirMatch match, Action<HirBlock> each)
    {
        var subject = Subject(match.Subject);
        if (State.Program.Picks(match, out var taken))
        {
            Arm(taken!, subject, each);
            return;
        }

        var join = Builder.NewBlock();
        foreach (var arm in match.Arms.SkipLast(1))
        {
            var then = Builder.NewBlock();
            var next = Builder.NewBlock();
            Builder.Seal(new MirBranch(Test(arm.Pattern, subject), then, next));
            Builder.Arm(then, join, () => Arm(arm, subject, each));
            Builder.Start(next);
        }

        Arm(match.Arms[^1], subject, each);
        Builder.Seal(new MirGoto(join));
        Builder.Start(join);
    }

    /// <summary>The subject's value: a word, or where a value stored in bytes lies.</summary>
    private MatchSubject Subject(HirExpression subject)
    {
        var type = State.Program.TypeOf(subject);
        return State.Layouts.IsScalar(type)
            ? new(type, State.Body.Translate(subject), null)
            : new(type, null, stored.Place(subject));
    }

    /// <summary>The arm's bindings, then its body. An arm with a `where` tests a type parameter, which does not lower yet.</summary>
    private void Arm(HirMatchArm arm, MatchSubject subject, Action<HirBlock> each)
    {
        if (arm.Where is { } where)
        {
            throw NotLowered.At(where.Span);
        }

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
        if (State.Program.Read(pattern.Variant) is { } variant)
        {
            return stored.Data.Is(pattern.Span, subject.At!, variant.Type, negated: false);
        }

        if (pattern is not HirLiteralPattern literal)
        {
            throw NotLowered.At(pattern.Span);
        }

        var compared = new MirLeaf(FloorOperation.Equal, State.Layouts.Stored(subject.Type),
            [subject.Value!, FunctionState.Constant(literal.Literal.Known)]);
        return State.Temporary(pattern.Span, State.Program.Bool, compared);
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
            if (State.Program.Read(pattern.Variant) is { } variant)
            {
                State.BindAt(pattern, stored.Variant(subject.At!, variant.Type));
            }
            else if (subject.Value is { } value)
            {
                State.Assign(State.Bind(pattern, pattern.Span, pattern.Name.Text, subject.Type), value);
            }
            else
            {
                State.BindAt(pattern, subject.At!);
            }

            return true;
        }

        public bool VisitVariant(HirVariantPattern pattern)
        {
            var variant = State.Program.Read(pattern.Variant)!;
            var payload = stored.Variant(subject.At!, variant.Type);
            foreach (var value in pattern.Values?.Parameters ?? [])
            {
                var (at, type) = stored.Field(payload, variant.Type, variant.HoldsOneValue ? variant.Fields[0].Name : value.Name.Text);
                if (State.Layouts.IsScalar(type))
                {
                    State.Assign(State.Bind(value, value.Span, value.Name.Text, type), stored.Load(value.Span, type, at));
                }
                else
                {
                    State.BindAt(value, at);
                }
            }

            return true;
        }
    }
}
