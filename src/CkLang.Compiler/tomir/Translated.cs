using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// What an expression translates to before its value has a local: an operand that holds it once its work is emitted, or
/// the last step still to take, which writes the value into the local it is handed, so a `let` or a write hands its own
/// local and no temporary is made. The cases are closed. Whoever translates an expression takes its value at once, so
/// the last step runs where the source has it.
/// </summary>
public abstract record Translated
{
    private Translated()
    {
    }

    /// <summary>The value in an operand: the operand that holds it, or the temporary <paramref name="temporary"/> makes, written.</summary>
    public abstract MirOperand Operand(Frame frame, Func<MirLocal> temporary);

    /// <summary>
    /// The value as a leaf's operand, which the leaf reads where it runs: a load of a scalar read in place, and any
    /// other value as <see cref="Operand"/> holds it.
    /// </summary>
    public virtual MirOperand Argument(Frame frame, Func<MirLocal> temporary) => Operand(frame, temporary);

    /// <summary>The value written into <paramref name="target"/>.</summary>
    public abstract void Into(MirLocal target, Frame frame);

    /// <summary>
    /// The same value, a value of <paramref name="from"/>, checked to fit <paramref name="type"/> once it is held;
    /// <paramref name="at"/> is the expression the check claims of.
    /// </summary>
    public abstract Translated Fitting(IntegerType type, IntegerType from, HirSpan at, Frame frame);

    /// <summary>A value <see cref="Value"/> already holds: a constant, a local, or a temporary the work before it wrote.</summary>
    public sealed record Held(MirOperand Value) : Translated
    {
        public override MirOperand Operand(Frame frame, Func<MirLocal> temporary) => Value;

        public override void Into(MirLocal target, Frame frame) => frame.Assign(target, Value);

        public override Translated Fitting(IntegerType type, IntegerType from, HirSpan at, Frame frame)
        {
            frame.CheckFits(Value, type, at);
            return this;
        }
    }

    /// <summary>
    /// A value whose last step writes a local. One checked to fit <see cref="Fits"/> is checked before any local of a
    /// narrower type takes it, so none ever holds a value it forbids: a step that checks its own value, as a leaf
    /// checks its answer, writes it checked, and any other is written into a temporary of the type it is a value of and
    /// checked there.
    /// </summary>
    public abstract record Written(Fit? Fits) : Translated
    {
        /// <summary>The last step, which writes <paramref name="target"/>, checked to fit <see cref="Fits"/> when it <see cref="ChecksItself"/>.</summary>
        protected abstract void Write(MirLocal target, Frame frame);

        /// <summary>Whether <see cref="Write"/> holds the value to <see cref="Fits"/> before it writes the local.</summary>
        protected abstract bool ChecksItself { get; }

        /// <summary>Whether the value is written into a temporary of its own type first, and checked there.</summary>
        private bool HeldFirst => Fits is not null && !ChecksItself;

        public override MirOperand Operand(Frame frame, Func<MirLocal> temporary)
        {
            var result = HeldFirst ? Unchecked(frame) : temporary();
            Write(result, frame);
            if (HeldFirst)
            {
                frame.CheckFits(new MirRead(result), Fits!.Type, Fits.At);
            }

            return new MirRead(result);
        }

        public override void Into(MirLocal target, Frame frame)
        {
            if (!HeldFirst)
            {
                Write(target, frame);
                return;
            }

            frame.Assign(target, Operand(frame, () => Unchecked(frame)));
        }

        /// <summary>
        /// A temporary of the type the value is of before it is checked to fit <see cref="Fits"/>, made while the
        /// expression the check claims of is worked on, since it holds that expression's value.
        /// </summary>
        private MirLocal Unchecked(Frame frame) => frame.State.Sink.Within(Fits!.At.Id, () => frame.NewLocal(null, Fits.From));

        /// <summary>One check against the narrower of two nested types; of two that only overlap, as u8 and i8, each in turn.</summary>
        public override Translated Fitting(IntegerType type, IntegerType from, HirSpan at, Frame frame) =>
            Fits is null ? this with { Fits = new(type, from, at) }
            : Fits.Type.HoldsAll(type) ? this with { Fits = Fits with { Type = type, At = at } }
            : type.HoldsAll(Fits.Type) ? this
            : new Held(Operand(frame, () => Unchecked(frame))).Fitting(type, from, at, frame);
    }

    /// <summary>
    /// A value an assignment computes: a leaf over operands already held, or a load from a place already reached. A
    /// leaf checks its own answer, the claim that it fits <see cref="Written.Fits"/> taken inside the format it works
    /// at.
    /// </summary>
    public sealed record Assigned(MirRvalue Value, Fit? Fits = null) : Written(Fits)
    {
        protected override bool ChecksItself => Value is MirLeaf;

        public override MirOperand Argument(Frame frame, Func<MirLocal> temporary) =>
            Value is MirLoad load && Fits is null ? new MirLoaded(load.Source) : Operand(frame, temporary);

        protected override void Write(MirLocal target, Frame frame)
        {
            if (Value is MirLeaf leaf && Fits is { } fit)
            {
                frame.Answers.Assign(target, leaf, Frame.Fits(fit.Type, leaf.At, fit.At.Id, FloorOperations.Fails(leaf.Operation)), fit.Spelling);
                return;
            }

            frame.Assign(target, Value);
        }
    }

    /// <summary>
    /// The word a call returns: <see cref="Callee"/> run on <see cref="Arguments"/>, already held, for the call at
    /// <see cref="At"/>, an <see cref="Operation"/> of an effect or not, which <see cref="Lends"/> a place to a mut parameter or not.
    /// </summary>
    public sealed record Called(MirFunctionId Callee, IReadOnlyList<MirOperand> Arguments, bool Operation, SourceId At, Fit? Fits = null) : Written(Fits)
    {
        /// <summary>Whether the call lends a place to a mut parameter, whose bytes the callee may write.</summary>
        public bool Lends { get; init; }

        protected override bool ChecksItself => false;

        protected override void Write(MirLocal target, Frame frame) => frame.Call(Callee, Arguments, Operation, target, At, lends: Lends);
    }

    /// <summary>
    /// A literal through a door: the call of <see cref="Callee"/>, the door's `from`, on <see cref="Arguments"/>, which
    /// <see cref="Door"/> marks, so the pass `Doors` runs it while compiling and writes the local the word it answers.
    /// </summary>
    public sealed record Opened(MirFunctionId Callee, IReadOnlyList<MirOperand> Arguments, MirDoor Door, SourceId At) : Written(Fits: null)
    {
        protected override bool ChecksItself => false;

        protected override void Write(MirLocal target, Frame frame) => frame.Call(Callee, Arguments, false, target, At, Door);
    }

    /// <summary>
    /// The integer type a value is checked to fit, the type <see cref="From"/> it is a value of before the check, the
    /// expression at <see cref="At"/> the check claims of, and the named arithmetic function whose e the leaf that makes
    /// the claim stands in, which answers it as <see cref="ClaimAnswers"/> says, or null where it raises.
    /// </summary>
    public sealed record Fit(IntegerType Type, IntegerType From, HirSpan At, ArithmeticSpelling? Spelling = null);
}
