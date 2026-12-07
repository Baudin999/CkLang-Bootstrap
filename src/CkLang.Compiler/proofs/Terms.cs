using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The <see cref="Term"/> of each value of one function that it computes from its parameters alone. A parameter the
/// function never writes holds the value it arrived with, and a local written once, by an assignment of a use or a leaf
/// over such values, holds the value that assignment computed, wherever it is read. Any other value, a load, a call's
/// result or a local written more than once, has no term.
/// </summary>
public sealed class Terms
{
    private readonly Dictionary<MirLocal, int> _parameters = [];
    private readonly Dictionary<MirLocal, MirRvalue?> _written = [];

    /// <summary>The terms of <paramref name="function"/>'s values: what each local is written with, once or more.</summary>
    public Terms(MirFunction function)
    {
        for (var index = 0; index < function.Parameters.Count; index++)
        {
            _parameters[function.Parameters[index]] = index;
        }

        foreach (var block in function.Blocks)
        {
            foreach (var statement in block.Statements)
            {
                if (statement is MirAssign assign)
                {
                    Wrote(assign.Target, assign.Value);
                }
            }

            if (block.Terminator is MirCall { Destination: { } destination })
            {
                Wrote(destination, null);
            }
        }
    }

    /// <summary>
    /// The term of the value <paramref name="check"/> claims of, each part bound by what <paramref name="facts"/>, the
    /// facts before it, know of it; null for a statement that checks no claim, a claim answered as a value, which puts
    /// none on a caller, a count the compiler keeps, and a value with no term.
    /// </summary>
    public Term? Claimed(MirStatement check, Facts facts)
    {
        if (check is MirCheckBound bound)
        {
            return Of(bound.Slot.Index, facts);
        }

        if (MirExits.Claim(check) is not { Answers: null, Count: false })
        {
            return null;
        }

        if (check is MirCheckFits fits)
        {
            return Of(fits.Value, facts);
        }

        return Computed(((MirAssign)check).Value, facts, []);
    }

    /// <summary>The term of <paramref name="operand"/>, each part bound by what <paramref name="facts"/> know of it; null when it has none.</summary>
    public Term? Of(MirOperand operand, Facts facts) => Of(operand, facts, []);

    private Term? Of(MirOperand operand, Facts facts, HashSet<MirLocal> reading)
    {
        if (operand is MirConstant constant)
        {
            return new Term.Constant(constant.Value, facts.Of(constant));
        }

        if (operand is not MirRead read)
        {
            return null;
        }

        var known = facts.Of(read.Local);
        if (_parameters.TryGetValue(read.Local, out var index))
        {
            if (_written.ContainsKey(read.Local))
            {
                return null;
            }

            return new Term.Parameter(index, known);
        }

        if (!_written.TryGetValue(read.Local, out var value))
        {
            return null;
        }

        if (value is null)
        {
            return null;
        }

        var entered = reading.Add(read.Local);
        if (!entered)
        {
            return null;
        }

        var computed = Computed(value, facts, reading);
        reading.Remove(read.Local);
        if (computed is null)
        {
            return null;
        }

        return new Term.Narrowed(computed, known);
    }

    /// <summary>
    /// The term of what <paramref name="value"/> computes, or null when it has none. A leaf's operands take the place
    /// of its own.
    /// </summary>
    private Term? Computed(MirRvalue value, Facts facts, HashSet<MirLocal> reading)
    {
        if (value is MirUse use)
        {
            return Of(use.Operand, facts, reading);
        }

        if (value is not MirLeaf leaf)
        {
            return null;
        }

        var operands = new List<Term>();
        foreach (var argument in leaf.Arguments)
        {
            if (Of(argument, facts, reading) is not { } operand)
            {
                return null;
            }

            operands.Add(operand);
        }

        return new Term.Leaf(leaf, operands);
    }

    /// <summary>
    /// <paramref name="local"/> written with <paramref name="value"/>, or by a call when it is null: a local written more
    /// than once keeps no value.
    /// </summary>
    private void Wrote(MirLocal local, MirRvalue? value)
    {
        if (_written.ContainsKey(local))
        {
            _written[local] = null;
            return;
        }

        _written[local] = value;
    }
}
