using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The value a claim checks, as its function computes it from the values its parameters arrive with: what a call that
/// passes known arguments knows of it. Each part is bound by what the facts knew of it where the claim is, so a test
/// before the claim keeps holding at every call. A term holds only parameters the function never writes, constants and
/// leaves over them, so it computes the same value wherever the claim is reached. Its <see cref="Shape"/> is what it
/// computes, apart from those bounds: two terms of one shape compute the same value. The cases are closed.
/// </summary>
public abstract record Term
{
    private Term()
    {
    }

    /// <summary>What is known of the value when the parameters arrive with <paramref name="arguments"/>, one for each.</summary>
    public abstract Known Of(IReadOnlyList<Known> arguments);

    /// <summary>
    /// This term at a call, which passes each parameter the value of the caller's term in <paramref name="terms"/>, known
    /// there as <paramref name="arguments"/> says: a term over the caller's parameters. Null when a parameter it reads
    /// arrives with a value the caller computes from more than its own parameters.
    /// </summary>
    public abstract Term? Called(IReadOnlyList<Term?> terms, IReadOnlyList<Known> arguments);

    /// <summary>Whether the value depends on a parameter, so a call may know more of it than its function does.</summary>
    public abstract bool Reads();

    /// <summary>What the term computes, apart from the bounds of its parts: the same text for two terms that compute the same value.</summary>
    public abstract string Shape { get; }

    /// <summary>
    /// This term and <paramref name="other"/>, of the same <see cref="Shape"/>, as one: each part bound by what either
    /// bounds it by, so the one term holds wherever either does.
    /// </summary>
    public abstract Term Joined(Term other);

    /// <summary>The value of the parameter at <see cref="Index"/> among its function's, which lies in <see cref="Within"/> at the claim.</summary>
    public sealed record Parameter(int Index, Known Within) : Term
    {
        public override Known Of(IReadOnlyList<Known> arguments) => arguments[Index].Meet(Within);

        public override Term? Called(IReadOnlyList<Term?> terms, IReadOnlyList<Known> arguments)
        {
            if (terms[Index] is not { } passed)
            {
                return null;
            }

            return new Narrowed(passed, Within.Meet(arguments[Index]));
        }

        public override bool Reads() => true;

        public override string Shape => $"p{Index}";

        public override Term Joined(Term other) => this with { Within = Within.Join(((Parameter)other).Within) };
    }

    /// <summary>The constant whose word is <see cref="Word"/>, known as <see cref="Value"/>, which no call changes.</summary>
    public sealed record Constant(Int128 Word, Known Value) : Term
    {
        public override Known Of(IReadOnlyList<Known> arguments) => Value;

        public override Term? Called(IReadOnlyList<Term?> terms, IReadOnlyList<Known> arguments) => this;

        public override bool Reads() => false;

        public override string Shape => $"c{Word}";

        public override Term Joined(Term other) => this;
    }

    /// <summary>The answer <see cref="Operation"/> computes over <see cref="Operands"/>, which takes the place of its own operands.</summary>
    public sealed record Leaf(MirLeaf Operation, IReadOnlyList<Term> Operands) : Term
    {
        public override Known Of(IReadOnlyList<Known> arguments)
        {
            var operands = new List<Known>();
            foreach (var operand in Operands)
            {
                operands.Add(operand.Of(arguments));
            }

            return RvalueFacts.Leaf(Operation, operands);
        }

        public override Term? Called(IReadOnlyList<Term?> terms, IReadOnlyList<Known> arguments)
        {
            var operands = new List<Term>();
            foreach (var operand in Operands)
            {
                if (operand.Called(terms, arguments) is not { } called)
                {
                    return null;
                }

                operands.Add(called);
            }

            return this with { Operands = operands };
        }

        public override bool Reads() => Operands.Any(operand => operand.Reads());

        /// <summary>
        /// The operation and what decides its answer, as <see cref="RvalueFacts.Leaf"/> reads it: its format, whether it
        /// wraps, and whether it carries a claim, then its operands.
        /// </summary>
        public override string Shape
        {
            get
            {
                var at = $"{Operation.At.Bits}{(Operation.At.Signed ? 's' : 'u')}";
                var operands = string.Join(",", Operands.Select(operand => operand.Shape));
                return $"{Operation.Operation}:{at}:{Operation.Wraps}:{Operation.Fits is null}({operands})";
            }
        }

        public override Term Joined(Term other)
        {
            var joined = new List<Term>();
            var others = ((Leaf)other).Operands;
            for (var index = 0; index < Operands.Count; index++)
            {
                joined.Add(Operands[index].Joined(others[index]));
            }

            return this with { Operands = joined };
        }
    }

    /// <summary>The value of <see cref="Inner"/>, which lies in <see cref="Within"/> at the claim.</summary>
    public sealed record Narrowed(Term Inner, Known Within) : Term
    {
        public override Known Of(IReadOnlyList<Known> arguments) => Inner.Of(arguments).Meet(Within);

        public override Term? Called(IReadOnlyList<Term?> terms, IReadOnlyList<Known> arguments)
        {
            if (Inner.Called(terms, arguments) is not { } inner)
            {
                return null;
            }

            return this with { Inner = inner };
        }

        public override bool Reads() => Inner.Reads();

        public override string Shape => $"n({Inner.Shape})";

        public override Term Joined(Term other)
        {
            var narrowed = (Narrowed)other;
            return new Narrowed(Inner.Joined(narrowed.Inner), Within.Join(narrowed.Within));
        }
    }
}
