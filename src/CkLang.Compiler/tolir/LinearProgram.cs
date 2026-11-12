using System.Numerics;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// A linear program over variables that are never negative: the most a sum of them, each times its weight, reaches
/// while every row holds. The simplex method solves it in two phases, exactly, in <see cref="Rational"/>: the first finds
/// a vertex where every row holds, the second climbs from it to the best. Bland's rule picks each pivot, the first
/// column that improves and the first row that limits it, so no pivot repeats and the method ends.
/// </summary>
public static class LinearProgram
{
    /// <summary>How a row's sum relates to its bound.</summary>
    public enum Relation
    {
        AtMost,
        Exactly,
        AtLeast,
    }

    /// <summary>
    /// The best of <paramref name="variables"/> variables, never negative, under <paramref name="rows"/>, each weighted
    /// by <paramref name="weights"/>; none when no values hold every row. A program whose sum grows without end is a
    /// compiler bug: each one the stack account builds is bounded.
    /// </summary>
    public static Solution? Maximise(int variables, IReadOnlyList<Row> rows, IReadOnlyList<BigInteger> weights)
    {
        var tableau = new Tableau(variables, rows);
        if (!tableau.Feasible())
        {
            return null;
        }

        tableau.Climb(weights);
        return tableau.Solution(weights);
    }

    /// <summary>
    /// A row: the sum of each variable of <paramref name="Terms"/> times its coefficient, related by
    /// <paramref name="Relation"/> to <paramref name="Bound"/>.
    /// </summary>
    public sealed record Row(IReadOnlyDictionary<int, BigInteger> Terms, Relation Relation, BigInteger Bound)
    {
        /// <summary>The row of <paramref name="variable"/> alone, related by <paramref name="relation"/> to <paramref name="bound"/>.</summary>
        public static Row Of(int variable, Relation relation, BigInteger bound) =>
            new(new Dictionary<int, BigInteger> { [variable] = 1 }, relation, bound);
    }

    /// <summary>The best sum, and the value of each variable that reaches it.</summary>
    public sealed record Solution(Rational Value, IReadOnlyList<Rational> Values);

    /// <summary>
    /// The simplex tableau: one line per row, each holding its coefficients and last its bound, and the column basic in
    /// it. Each row's bound is made at least 0, a row at most its bound takes a slack column, one at least its bound a
    /// surplus column, and every row not at most its bound an artificial column, which starts basic and the first
    /// phase drives to 0.
    /// </summary>
    private sealed class Tableau
    {
        private readonly int _variables;
        private readonly int _columns;
        private readonly HashSet<int> _artificial = [];
        private readonly List<Rational[]> _lines = [];
        private readonly List<int> _basis = [];

        public Tableau(int variables, IReadOnlyList<Row> rows)
        {
            _variables = variables;
            _columns = variables;
            foreach (var row in rows)
            {
                _columns += Flipped(row.Relation, row.Bound) == Relation.AtLeast ? 2 : 1;
            }

            var next = variables;
            foreach (var row in rows)
            {
                var sign = row.Bound.Sign < 0 ? BigInteger.MinusOne : BigInteger.One;
                var relation = Flipped(row.Relation, row.Bound);
                var line = new Rational[_columns + 1];

                foreach (var (variable, coefficient) in row.Terms)
                {
                    line[variable] = sign * coefficient;
                }

                line[_columns] = sign * row.Bound;
                var basic = next;
                if (relation != Relation.Exactly)
                {
                    line[next] = relation == Relation.AtMost ? BigInteger.One : BigInteger.MinusOne;
                    next++;
                }

                if (relation != Relation.AtMost)
                {
                    line[next] = BigInteger.One;
                    _artificial.Add(next);
                    basic = next;
                    next++;
                }

                _lines.Add(line);
                _basis.Add(basic);
            }
        }

        /// <summary>
        /// The first phase: drives the artificial columns to 0, and answers whether it could, every row holding. A
        /// row left with an artificial column basic at 0 takes another basic column in its place, or, if it has none,
        /// repeats the other rows and goes.
        /// </summary>
        public bool Feasible()
        {
            var costs = new Rational[_columns];
            for (var column = 0; column < _columns; column++)
            {
                costs[column] = _artificial.Contains(column) ? BigInteger.MinusOne : BigInteger.Zero;
            }

            Pivot(costs, true);
            for (var line = 0; line < _lines.Count; line++)
            {
                if (_artificial.Contains(_basis[line]) && _lines[line][_columns].Sign > 0)
                {
                    return false;
                }
            }

            for (var line = _lines.Count - 1; line >= 0; line--)
            {
                if (!_artificial.Contains(_basis[line]))
                {
                    continue;
                }

                if (Replacement(line) is { } column)
                {
                    Swap(line, column);
                    continue;
                }

                _lines.RemoveAt(line);
                _basis.RemoveAt(line);
            }

            return true;
        }

        /// <summary>The first column of <paramref name="line"/> that is not artificial and not 0, or none.</summary>
        private int? Replacement(int line)
        {
            for (var column = 0; column < _columns; column++)
            {
                if (_artificial.Contains(column))
                {
                    continue;
                }

                if (_lines[line][column].Sign != 0)
                {
                    return column;
                }
            }

            return null;
        }

        /// <summary>The second phase: climbs to the best sum of <paramref name="weights"/>, no artificial column entering.</summary>
        public void Climb(IReadOnlyList<BigInteger> weights)
        {
            var costs = new Rational[_columns];
            for (var column = 0; column < _columns; column++)
            {
                costs[column] = column < _variables ? weights[column] : BigInteger.Zero;
            }

            Pivot(costs, false);
        }

        /// <summary>The value of each variable at the vertex reached, and their sum by <paramref name="weights"/>.</summary>
        public Solution Solution(IReadOnlyList<BigInteger> weights)
        {
            var values = new Rational[_variables];

            for (var line = 0; line < _lines.Count; line++)
            {
                if (_basis[line] < _variables)
                {
                    values[_basis[line]] = _lines[line][_columns];
                }
            }

            var value = Rational.Zero;
            for (var variable = 0; variable < _variables; variable++)
            {
                value += values[variable] * weights[variable];
            }

            return new Solution(value, values);
        }

        /// <summary>
        /// Pivots until no column improves the sum of <paramref name="costs"/>: the first column that does enters, an
        /// artificial one only when <paramref name="artificial"/> allows it, and the row that limits it first leaves,
        /// of two that limit it equally the one whose basic column comes first.
        /// </summary>
        private void Pivot(Rational[] costs, bool artificial)
        {
            while (Entering(costs, artificial) is { } column)
            {
                var leaving = -1;
                var least = Rational.Zero;
                for (var line = 0; line < _lines.Count; line++)
                {
                    var coefficient = _lines[line][column];
                    if (coefficient.Sign <= 0)
                    {
                        continue;
                    }

                    var ratio = _lines[line][_columns] / coefficient;
                    if (leaving < 0 || ratio < least || (ratio == least && _basis[line] < _basis[leaving]))
                    {
                        leaving = line;
                        least = ratio;
                    }
                }

                if (leaving < 0)
                {
                    throw new InvalidOperationException("compiler bug: the stack account built a linear program whose sum grows without end");
                }

                Swap(leaving, column);
            }
        }

        /// <summary>The first column whose reduced cost under <paramref name="costs"/> is above 0, or none.</summary>
        private int? Entering(Rational[] costs, bool artificial)
        {
            for (var column = 0; column < _columns; column++)
            {
                if (!artificial && _artificial.Contains(column))
                {
                    continue;
                }

                var reduced = costs[column];
                for (var line = 0; line < _lines.Count; line++)
                {
                    reduced -= costs[_basis[line]] * _lines[line][column];
                }

                if (reduced.Sign > 0)
                {
                    return column;
                }
            }

            return null;
        }

        /// <summary>Makes <paramref name="column"/> basic in <paramref name="line"/>, cleared from every other line.</summary>
        private void Swap(int line, int column)
        {
            var pivot = _lines[line];
            var divisor = pivot[column];
            for (var each = 0; each <= _columns; each++)
            {
                pivot[each] /= divisor;
            }

            for (var each = 0; each < _lines.Count; each++)
            {
                var other = _lines[each];
                var factor = other[column];
                if (each == line || factor.Sign == 0)
                {
                    continue;
                }

                for (var at = 0; at <= _columns; at++)
                {
                    other[at] -= factor * pivot[at];
                }
            }

            _basis[line] = column;
        }

        /// <summary><paramref name="relation"/> once its row is multiplied by -1 if <paramref name="bound"/> is below 0.</summary>
        private static Relation Flipped(Relation relation, BigInteger bound)
        {
            if (bound.Sign >= 0 || relation == Relation.Exactly)
            {
                return relation;
            }

            if (relation == Relation.AtMost)
            {
                return Relation.AtLeast;
            }

            return Relation.AtMost;
        }
    }
}
