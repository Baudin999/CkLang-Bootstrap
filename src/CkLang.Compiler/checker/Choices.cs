using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the choices of a body, an `if` and a `match`, and the blocks they choose between. A condition is a Bool. A
/// choice whose value is used answers one type from every branch or arm, each typed by the value function it is handed:
/// by itself, or against the type its place expects. One whose value is unused answers none. A branch or an arm opens a
/// scope narrowed by what its condition or its pattern proves, by the <see cref="NarrowingRule"/>, and a branch a known
/// condition or subject rules out is dead, so a call in it is no call site.
/// </summary>
public sealed class Choices(CheckerState state, TypeChecker checker, NarrowingRule rule, Writes writes, IReadOnlyList<HirTrait> traits)
{
    private const string BranchWithoutValue = "this branch ends without a value, and the `if` answers one";
    private const string ArmWithoutValue = "this arm ends without a value, and the `match` answers one";

    /// <summary>
    /// An `if` whose value is used: it needs an `else`, and every branch answers a value of the type the first one
    /// answers, each value typed by <paramref name="value"/>: by itself, or against the type the `if`'s place expects.
    /// </summary>
    public CkType Conditional(HirIf conditional, Func<HirExpression, CkType> value, CkType? unit = null)
    {
        RequireTruth(conditional.Condition);
        if (conditional.Otherwise is null)
        {
            throw Refuse.At(state.Sink, conditional.Span, conditional.Word,
                "this `if` has no `else`, so it has no value when its condition is false",
                "Write an `else` branch, or use the `if` where its value is unused.", ErrorCodes.NotExhaustive);
        }

        return Branches(conditional, value, unit);
    }

    /// <summary>
    /// The branches of <paramref name="choice"/>, whose condition is checked and which has an `else`: each answers a
    /// value typed by <paramref name="value"/>, of the type the first one answers. A branch a known condition rules
    /// out is dead, and a call in it is no call site.
    /// </summary>
    public CkType Branches(HirIf choice, Func<HirExpression, CkType> value, CkType? unit = null)
    {
        var otherwise = choice.Otherwise!;
        var dead = Dead(choice);
        var type = Valued(choice.Then, choice.Then != dead, value, choice: choice, unit: unit);
        var other = Valued(otherwise, otherwise != dead, value, choice: choice, unit: unit);
        if (other != type)
        {
            throw Refuse.At(state.Sink, Answer(otherwise),
                $"this branch answers {other}, but the first branch answers {type}",
                "Make every branch of the `if` answer a value of one type.", ErrorCodes.Mismatch);
        }

        return type;
    }

    /// <summary>Where <paramref name="block"/> answers its value: its tail, or the block itself where it ends without one and answers Unit.</summary>
    private static HirSpan Answer(HirBlock block) => block.Tail is { } tail ? Spans.Written(tail) : block.Span;

    /// <summary>
    /// <paramref name="expected"/> when a block that ends without a value answers it: Unit, or a union with a Unit side,
    /// as `Unit or DiskFull`; else null.
    /// </summary>
    public CkType? Unit(CkType expected)
    {
        var unit = state.Program.Items.Unit;
        if (expected == unit)
        {
            return expected;
        }

        if (expected is UnionType union && union.Sides.Contains(unit))
        {
            return expected;
        }

        return null;
    }

    /// <summary>An `if` whose value is unused needs no `else`, and none of its branches answers a value.</summary>
    public void Valueless(HirIf conditional)
    {
        RequireTruth(conditional.Condition);
        var dead = Dead(conditional);
        Valueless(conditional.Then, conditional.Then != dead, conditional);
        if (conditional.Otherwise is { } otherwise)
        {
            Valueless(otherwise, otherwise != dead, conditional);
        }

        state.Write(conditional.Type, null);
    }

    /// <summary>
    /// A block whose value is unused, a loop body, a branch or an arm, ends with no expression: an `if`, a `match` or a
    /// call at its end is a statement of it.
    /// </summary>
    public void Valueless(HirBlock block, bool live = true, HirIf? choice = null)
    {
        Open(block, live, choice);
        if (block.Tail is { } tail)
        {
            throw Refuse.At(state.Sink, tail, "this block has no value, so it cannot end with an expression",
                "Write the expression as a statement, or move it out of the block.", ErrorCodes.BlockHasValue);
        }

        state.Scopes.Pop();
    }

    /// <summary>A `match` whose value is unused: none of its arms answers a value.</summary>
    public void Valueless(HirMatch match)
    {
        Arms(match, (body, live) => Valueless(body, live));
        state.Write(match.Type, null);
    }

    /// <summary>
    /// The type a branch of an `if` or an arm of a `match` whose value is used answers: its statements first, then its
    /// tail, which <paramref name="value"/> types. One without a tail answers <paramref name="unit"/>, the type its place
    /// expects when that holds Unit, and is refused with <paramref name="missing"/> where it is null.
    /// </summary>
    private CkType Valued(HirBlock block, bool live, Func<HirExpression, CkType> value, string missing = BranchWithoutValue, HirIf? choice = null,
        CkType? unit = null)
    {
        Open(block, live, choice);
        CkType type;
        if (block.Tail is null && unit is not null)
        {
            type = unit;
        }
        else
        {
            type = Refuse.Usable(value(Tail(block, missing)));
        }

        state.Scopes.Pop();
        return type;
    }

    /// <summary>
    /// A `match` whose value is used: every arm answers a value of the type the first one answers, each value typed by
    /// <paramref name="value"/>: by itself, or against the type the match's place expects.
    /// </summary>
    public CkType Matched(HirMatch match, Func<HirExpression, CkType> value, CkType? unit = null)
    {
        var types = new List<CkType>();
        Arms(match, (body, live) => types.Add(Valued(body, live, value, ArmWithoutValue, unit: unit)));
        var (other, at) = types.Zip(match.Arms).FirstOrDefault(arm => arm.First != types[0]);
        if (other is not null)
        {
            throw Refuse.At(state.Sink, Answer(at.Body),
                $"this arm answers {other}, but the first arm answers {types[0]}",
                "Make every arm of the `match` answer a value of one type.", ErrorCodes.Mismatch);
        }

        return types[0];
    }

    /// <summary>
    /// Each arm of <paramref name="match"/>, written and checked like a lambda: its pattern is its parameter. Every
    /// pattern is checked against the subject's type first, and together they must cover it. Then each body runs
    /// through <paramref name="body"/> in a scope where its pattern's names are bound, read only, and that each arm
    /// narrows by <see cref="NarrowingRule.RuleOut"/>. The scope is not fenced: an arm runs in place, so it writes what its block may
    /// write, except a name the subject reads while its names bind the subject's place. A known subject leaves every arm
    /// but the one it takes dead, and a call there is no call site. An arm with a `where` also assumes its test, and
    /// since the test may fail, it covers nothing and rules nothing out of the arms after it; an arm after it that it
    /// <see cref="MatchPatterns.Covers"/> assumes its test failed. A `mut match` binds the filled slot of a list where it
    /// lies, as a `mut for` binds its element: its subject is a slot <see cref="Writes.MatchedSlot"/> lets it write, its
    /// arms are `Some(slot)` and `None`, each an imperative region, and a write of `slot` writes the list.
    /// </summary>
    private void Arms(HirMatch match, Action<HirBlock, bool> body)
    {
        var subject = Refuse.Usable(match.Subject.Accept(checker));
        (HirName Root, HirExpression List)? slotted = null;
        if (match.Mut is not null)
        {
            slotted = writes.MatchedSlot(match);
        }

        var narrowed = rule.Narrows(match.Subject, subject);
        var patterns = new MatchPatterns(match, subject, state, checker.Written, rule.RuledOut(narrowed), traits, Literal);
        var binds = new List<IReadOnlyList<(IHirLocalPattern Binding, CkType Type)>>();
        foreach (var arm in match.Arms)
        {
            var testsType = false;
            if (arm.Where is { } where)
            {
                Test(where);
                testsType = true;
            }

            binds.Add(patterns.Binds(arm.Pattern, testsType));
            if (slotted is not null)
            {
                RequireSlotArm(arm);
            }
        }

        patterns.Complete();
        var code = state.Known.Arms(match);
        var tested = TypeParameter.Testing(subject);
        var before = new List<object>();
        foreach (var (arm, names) in match.Arms.Zip(binds))
        {
            if (slotted is { } matched)
            {
                state.Scopes.MatchSlot(matched.List, matched.Root, arm.Slot);
            }
            else if (names.Count == 0)
            {
                state.Scopes.Push();
            }
            else
            {
                state.Scopes.Match(match.Subject);
            }

            var named = state.Program.Case(arm.Pattern);
            if (narrowed is { } narrowing)
            {
                rule.RuleOut(narrowing, before, arm.Pattern);
            }

            if (named is not null && arm.Where is null && patterns.CoversCase(arm.Pattern))
            {
                before.Add(named);
            }

            AssumeArm(match, arm, patterns, tested);
            foreach (var (binding, type) in names)
            {
                // The pattern checked the type its own binding writes, which may name a variant rather than a type.
                state.Write(binding.Stored, type);
                if (binding is HirBindingPattern bound)
                {
                    state.Write(bound.LiesIn, bound == arm.Slot ? slotted?.Root : null);
                }
            }

            body(arm.Body, code.Contains(arm));
            state.Scopes.Pop();
        }

        if (match.Mut is not null)
        {
            // RequireSlotArm leaves `Some(slot)` the one arm that binds the slot, and the checked arms cover Some once.
            var slot = match.Arms.Select(arm => arm.Slot).FirstOrDefault(bound => bound is not null);
            writes.RequireChanged(match, slot);
        }
    }

    /// <summary>
    /// Refuses <paramref name="arm"/>, an arm of a `mut match` whose pattern is read, unless it binds the filled slot
    /// whole, `Some(slot)`, or takes the empty one, `None`, and tests no type, by a `where` or a typed binding such as
    /// `Some(s: Square)`: the slot is bound where it lies, so no pattern looks inside it.
    /// </summary>
    private void RequireSlotArm(HirMatchArm arm)
    {
        var variant = state.Program.Read(arm.Pattern.Variant);
        if (arm.Where is null && variant is { HoldsOneValue: true } && arm.Slot is not null)
        {
            return;
        }

        if (arm.Where is null && variant is { HoldsOneValue: false })
        {
            return;
        }

        var written = Spans.Text(arm.Pattern.Span);
        if (arm.Where is not null)
        {
            written += " where …";
        }

        throw Refuse.At(state.Sink, arm.Pattern.Span,
            $"an arm of a `mut match` binds the filled slot whole, as `Some(slot)`, or takes the empty one, `None`, and `{written}` is neither",
            "Write `| Some(slot) => …` and `| None => …`, and match the slot's value inside the arm, or drop the `mut`.",
            ErrorCodes.MutMatchArm);
    }

    /// <summary>
    /// What the scope of <paramref name="arm"/> assumes: when the subject is a type parameter <paramref name="tested"/>, that
    /// it is not the pattern of each earlier arm without a `where` and is the arm's own; that each earlier arm with a
    /// `where` that covers this arm's pattern failed; and the arm's own `where`.
    /// </summary>
    private void AssumeArm(HirMatch match, HirMatchArm arm, MatchPatterns patterns, TypeParameter? tested)
    {
        var earlier = match.Arms.TakeWhile(other => other != arm).ToList();
        if (tested is not null)
        {
            foreach (var before in earlier.Where(other => other.Where is null))
            {
                state.Scopes.Assume(new TypeTest(before.Pattern, tested, false));
            }

            state.Scopes.Assume(new TypeTest(arm.Pattern, tested, true));
        }

        foreach (var before in earlier.Where(other => patterns.Covers(other.Pattern, arm.Pattern)))
        {
            if (before.Where is { } failed)
            {
                state.Scopes.Assume(state.Program.Read(failed.Test)! with { Holds = false });
            }
        }

        if (arm.Where is { } where)
        {
            state.Scopes.Assume(state.Program.Read(where.Test)!);
        }
    }

    /// <summary>
    /// The literal pattern <paramref name="literal"/>, an integer, a char or a truth, which matches a value of
    /// <paramref name="type"/> of its own kind and fits it as a `let`'s value fits its type: the subject's when it is
    /// <paramref name="top"/>, or a part's inside it.
    /// </summary>
    public void Literal(HirLiteralPattern literal, CkType type, bool top)
    {
        var matched = top ? "this match is on" : "the value it matches is";
        var (pattern, matches) = literal.Literal switch
        {
            HirBool => ("a truth", "a Bool"),
            HirChar => ("a char", "a Char"),
            _ => ("an integer", "a number"),
        };
        var fits = literal.Literal switch
        {
            HirBool => type is BoolType,
            HirChar => type is CharType,
            _ => type is IntegerType,
        };
        if (!fits)
        {
            throw Refuse.At(state.Sink, literal.Literal, $"{pattern} pattern matches {matches}, and {matched} {type}",
                LiteralHelp(type), ErrorCodes.Mismatch);
        }

        checker.Expect(literal.Literal, type);
    }

    /// <summary>What a literal pattern that does not fit a value of <paramref name="type"/> should be instead.</summary>
    private static string LiteralHelp(CkType type)
    {
        if (type is BoolType)
        {
            return MatchPatterns.TruthHelp;
        }

        if (type is IntegerType or CharType)
        {
            return "Write an arm of the subject's own kind: a char literal on a Char, an integer on an integer.";
        }

        if (type is UnionType union)
        {
            return $"Match each side by its type, as in `| n: {union.Sides[0].Source} =>`.";
        }

        if (type is DataType)
        {
            return "Name its variants, one arm for each.";
        }

        return $"Bind the whole value with its type, as in `| n: {type.Source} =>`.";
    }

    /// <summary>
    /// The test the `where` of an arm writes, `where T is Area`: one guard of a type parameter here, guarded or not, read
    /// as a function's guard is, whose narrower guard decides it in each specialisation.
    /// </summary>
    private void Test(HirWhere where)
    {
        if (where.Guards is not [var guard])
        {
            throw Refuse.At(state.Sink, where.Guards[1].Span, "an arm's `where` tests one type parameter",
                "Test one type parameter per arm, joining its traits with `and`, as in `where T is Area and Sides`.", ErrorCodes.ArmGuardParameters);
        }

        var (parameter, narrower) = checker.Written.Test(guard);
        state.Write(where.Narrower, narrower);
        state.Write(where.Test, new TypeTest(where, parameter, true));
    }

    /// <summary>The tail of a block whose value is used; one without a tail is refused with <paramref name="missing"/>.</summary>
    public HirExpression Tail(HirBlock block, string missing)
    {
        if (block.Tail is { } tail)
        {
            return tail;
        }

        if (block.Close is { } close)
        {
            throw Refuse.At(state.Sink, block.Span, close, missing, "End it with an expression, without a `;`.", ErrorCodes.BlockWithoutValue);
        }

        throw Refuse.At(state.Sink, block.Span, missing, "End it with an expression, without a `;`.", ErrorCodes.BlockWithoutValue);
    }

    /// <summary>
    /// Opens the scope of a block, which the caller pops, and checks its statements. A call in a block that is not
    /// <paramref name="live"/> is no call site. A branch of a <paramref name="choice"/> is narrowed by every type test
    /// its condition proves there, as `s is P &amp;&amp; t is Q` proves both in its then. The block holds each test of a
    /// type parameter around it, which decides the instances it runs in.
    /// </summary>
    public void Open(HirBlock block, bool live = true, HirIf? choice = null)
    {
        state.Scopes.Push(live);
        if (choice is not null)
        {
            foreach (var (test, holds) in CheckedProgram.Facts(choice.Condition, block == choice.Then))
            {
                rule.Narrow(test, holds);
            }
        }

        state.Write(block.Under, state.Scopes.Narrowing.Under);
        checker.CheckStatements(block.Statements);
    }

    /// <summary>The branch of <paramref name="choice"/> that is dead by <see cref="KnownValues.Choose"/>, or null.</summary>
    private HirBlock? Dead(HirIf choice)
    {
        var known = state.Known.Choose(choice);
        if (known is null)
        {
            return null;
        }

        if (known.Code == choice.Then)
        {
            return choice.Otherwise;
        }

        return choice.Then;
    }

    /// <summary>The condition of an `if` or a `while` is a Bool; nothing else converts into one.</summary>
    public void RequireTruth(HirExpression condition)
    {
        var type = Refuse.Usable(condition.Accept(checker));
        if (type != state.Program.Items.Bool)
        {
            throw Refuse.At(state.Sink, condition, $"this condition is {type}, but a condition is a Bool", "Write a comparison, as in `n > 0`.",
                ErrorCodes.ConditionNotBool);
        }
    }
}
