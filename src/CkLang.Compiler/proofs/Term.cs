using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The value a claim checks, as its function computes it from the values its parameters arrive with: what a call that
/// passes known arguments knows of it. Each part is bound by what the facts knew of it where the claim is, so a test
/// before the claim keeps holding at every call. A term holds only parameters the function never writes, the fields of
/// a value a parameter passes by its address that nothing writes, constants, leaves over them, and choices between
/// such terms, so it computes the same value wherever the claim is reached, or one of the values its choices may take;
/// what a loop computes from them is a <see cref="Run"/> of its function, which a call that passes known words knows.
/// Its <see cref="Shape"/> is what it computes, apart from those bounds: two terms of one shape compute the same value.
/// The cases are closed.
/// </summary>
public abstract record Term
{
    private Term()
    {
    }

    /// <summary>What is known of the value when a call passes its parameters as <paramref name="passing"/> says.</summary>
    public abstract Known Of(Passing passing);

    /// <summary>
    /// This term at a call, which passes each parameter as <paramref name="passing"/> says: a term over the caller's
    /// parameters. Null when a value it reads arrives with one the caller computes from more than its own parameters.
    /// </summary>
    public abstract Term? Called(Passing passing);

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
        public override Known Of(Passing passing) => passing.Of(Index).Meet(Within);

        public override Term? Called(Passing passing)
        {
            if (passing.TermOf(Index) is not { } passed)
            {
                return null;
            }

            return new Narrowed(passed, Within.Meet(passing.Of(Index)));
        }

        public override bool Reads() => true;

        public override string Shape => $"p{Index}";

        public override Term Joined(Term other) => this with { Within = Within.Join(((Parameter)other).Within) };
    }

    /// <summary>
    /// The scalar the function reads at <see cref="Read"/>, a field of the value the parameter at <see cref="Index"/>
    /// passes by its address, which lies in <see cref="Within"/> at the claim.
    /// </summary>
    public sealed record Field(int Index, MirPlace Read, Known Within) : Term
    {
        public override Known Of(Passing passing) => passing.Field(Index, Read).Meet(Within);

        public override Term? Called(Passing passing)
        {
            if (passing.FieldTerm(Index, Read) is not { } passed)
            {
                return null;
            }

            return new Narrowed(passed, Within.Meet(passing.Field(Index, Read)));
        }

        public override bool Reads() => true;

        /// <summary>The parameter and the field each step takes, as `p1.0.2`.</summary>
        public override string Shape => $"p{Index}.{string.Join(".", Read.Steps.OfType<MirField>().Select(step => step.Field))}";

        public override Term Joined(Term other) => this with { Within = Within.Join(((Field)other).Within) };
    }

    /// <summary>The constant whose word is <see cref="Word"/>, known as <see cref="Value"/>, which no call changes.</summary>
    public sealed record Constant(Int128 Word, Known Value) : Term
    {
        public override Known Of(Passing passing) => Value;

        public override Term? Called(Passing passing) => this;

        public override bool Reads() => false;

        public override string Shape => $"c{Word}";

        public override Term Joined(Term other) => this;
    }

    /// <summary>The answer <see cref="Operation"/> computes over <see cref="Operands"/>, which takes the place of its own operands.</summary>
    public sealed record Leaf(MirLeaf Operation, IReadOnlyList<Term> Operands) : Term
    {
        public override Known Of(Passing passing)
        {
            var operands = new List<Known>();
            foreach (var operand in Operands)
            {
                operands.Add(operand.Of(passing));
            }

            return RvalueFacts.Leaf(Operation, operands);
        }

        public override Term? Called(Passing passing)
        {
            var operands = new List<Term>();
            foreach (var operand in Operands)
            {
                if (operand.Called(passing) is not { } called)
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

    /// <summary>
    /// One of the values of <see cref="Choices"/>, as a local each path writes with its own takes the one its path
    /// wrote: whatever any of them may be.
    /// </summary>
    public sealed record Choice(IReadOnlyList<Term> Choices) : Term
    {
        public override Known Of(Passing passing)
        {
            var known = Choices[0].Of(passing);
            foreach (var choice in Choices.Skip(1))
            {
                known = known.Join(choice.Of(passing));
            }

            return known;
        }

        public override Term? Called(Passing passing)
        {
            var choices = new List<Term>();
            foreach (var choice in Choices)
            {
                if (choice.Called(passing) is not { } called)
                {
                    return null;
                }

                choices.Add(called);
            }

            return this with { Choices = choices };
        }

        public override bool Reads() => Choices.Any(choice => choice.Reads());

        public override string Shape => $"one of({string.Join(",", Choices.Select(choice => choice.Shape))})";

        public override Term Joined(Term other)
        {
            var joined = new List<Term>();
            var others = ((Choice)other).Choices;
            for (var index = 0; index < Choices.Count; index++)
            {
                joined.Add(Choices[index].Joined(others[index]));
            }

            return this with { Choices = joined };
        }
    }

    /// <summary>
    /// What <see cref="Function"/>, one of <see cref="Program"/>, computes as it runs on <see cref="Arguments"/>, one per parameter: the word it
    /// returns where <see cref="Check"/> is null, else every value its claim <see cref="Check"/> checks, as a loop
    /// computes them, which no other term writes. A call whose every argument is one known word knows it through the
    /// body, which <see cref="Runs"/> runs on them: no value where the run raises before it returns or never reaches
    /// the claim. Any other call knows of it what <see cref="Within"/> says, the facts at the claim or at the returns.
    /// </summary>
    public sealed record Run(MirProgram Program, MirFunction Function, MirStatement? Check, IReadOnlyList<Term> Arguments, Known Within)
        : Term
    {
        public override Known Of(Passing passing)
        {
            if (Check is not null)
            {
                return Of(Claimed(passing));
            }

            if (Words(passing) is not { } words)
            {
                return Within;
            }

            if (Runs.Returned(Program, Function, words) is not { } ending)
            {
                return Within;
            }

            if (ending.Raised || ending.Value is not { } value)
            {
                return KnownInteger.Of(new Interval(1, 0), []);
            }

            return KnownInteger.Of(new Interval(value, value), []);
        }

        /// <summary>
        /// What <see cref="Check"/>, the claim this term computes, checks at a call that passes its parameters as
        /// <paramref name="passing"/> says, the callee run once on them; null where an argument is not one known word,
        /// or the run knows nothing.
        /// </summary>
        public Runs.Claim? Claimed(Passing passing)
        {
            if (Words(passing) is not { } words)
            {
                return null;
            }

            return Runs.Claimed(Program, Function, words, Check!);
        }

        /// <summary>What <paramref name="claim"/>, a run's, knows of the claim's value: every value it checked, or <see cref="Within"/> where it knows nothing.</summary>
        public Known Of(Runs.Claim? claim)
        {
            if (claim is null)
            {
                return Within;
            }

            if (claim.Values.Count == 0)
            {
                return KnownInteger.Of(new Interval(1, 0), []);
            }

            return KnownInteger.Of(new Interval(claim.Values.Min(), claim.Values.Max()), []);
        }

        /// <summary>The one word each argument is at a call that passes as <paramref name="passing"/> says; null where one is not known so.</summary>
        private List<Int128>? Words(Passing passing)
        {
            var words = new List<Int128>();
            foreach (var argument in Arguments)
            {
                if (argument.Of(passing) is not KnownInteger { Range: { Empty: false } range } || range.Lo != range.Hi)
                {
                    return null;
                }

                words.Add(range.Lo);
            }

            return words;
        }

        public override Term? Called(Passing passing)
        {
            var arguments = new List<Term>();
            foreach (var argument in Arguments)
            {
                if (argument.Called(passing) is not { } called)
                {
                    return null;
                }

                arguments.Add(called);
            }

            return this with { Arguments = arguments };
        }

        public override bool Reads() => Arguments.Any(argument => argument.Reads());

        public override string Shape => $"run({string.Join(",", Arguments.Select(argument => argument.Shape))})";

        public override Term Joined(Term other)
        {
            var run = (Run)other;
            var joined = new List<Term>();
            for (var index = 0; index < Arguments.Count; index++)
            {
                joined.Add(Arguments[index].Joined(run.Arguments[index]));
            }

            return this with { Arguments = joined, Within = Within.Join(run.Within) };
        }

        /// <summary>
        /// The run of <paramref name="function"/>, one of <paramref name="program"/>, over its own parameters, each of
        /// its type, for <paramref name="check"/>, or its word where that is null, known as <paramref name="within"/>
        /// where the run does not run; null where <see cref="Runs.Runnable"/> says it never runs, or it takes no
        /// parameter, whose value no call bounds.
        /// </summary>
        public static Run? Over(MirProgram program, MirFunction function, MirStatement? check, Known within)
        {
            var types = program.Types;
            if (function.Parameters.Count == 0 || !Runs.Runnable(function, types))
            {
                return null;
            }

            var parameters = new List<Term>();
            foreach (var parameter in function.Parameters)
            {
                var type = types[function.Locals[parameter.Index].Type];
                parameters.Add(new Parameter(parameters.Count, KnownInteger.Of(Interval.Of(type), [])));
            }

            return new Run(program, function, check, parameters, within);
        }
    }

    /// <summary>The value of <see cref="Inner"/>, which lies in <see cref="Within"/> at the claim.</summary>
    public sealed record Narrowed(Term Inner, Known Within) : Term
    {
        public override Known Of(Passing passing) => Inner.Of(passing).Meet(Within);

        public override Term? Called(Passing passing)
        {
            if (Inner.Called(passing) is not { } inner)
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
