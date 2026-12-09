using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Judges what each function requires of its callers at every call of it, from a summary of the callee: the term of
/// each value it requires, over its parameters, the fields of those it takes by address, the locals that choose between
/// such terms and the results of the calls it makes over them, read with what the facts at the call know of each
/// argument and of each field it passes. A call
/// whose facts prove a requirement meets it. A call that does not, in a function that takes requirements itself, whose
/// arguments for it come from that function's own parameters, passes it on to that function's callers, as a term over
/// those parameters. Any other call is reported, where the unknown value comes in, and the claim's check stays in its
/// function, which no instance splits per call; but where the call knows every value but the counts of levels its
/// callers count as the program runs, no value it passes is to blame, and the claim is reported where it is. A claim every call that reaches it proves loses its check. A function
/// takes requirements of its callers when a call reaches it and it is no root, where a run starts and which takes none,
/// nor on a call cycle, whose callers include itself: the claims of any other are judged from its parameters' types.
/// </summary>
public sealed class Requirements
{
    private readonly IReadOnlyList<ProvenFunction> _proven;
    private readonly bool[] _takes;
    private readonly List<Requirement>?[] _held;
    private readonly bool[] _holding;
    private readonly List<Meeting> _meetings = [];

    private Requirements(IReadOnlyList<ProvenFunction> proven, IReadOnlyList<MirFunctionId> roots)
    {
        _proven = proven;
        _takes = new bool[proven.Count];
        _held = new List<Requirement>?[proven.Count];
        _holding = new bool[proven.Count];
        foreach (var function in proven)
        {
            foreach (var site in function.Sites)
            {
                if (site.Reached)
                {
                    _takes[site.Call.Callee.Index] = true;
                }
            }
        }

        foreach (var root in roots)
        {
            _takes[root.Index] = false;
        }

        for (var index = 0; index < proven.Count; index++)
        {
            if (proven[index].Function.Recursion is not null)
            {
                _takes[index] = false;
            }
        }
    }

    /// <summary>Every requirement of the functions of <paramref name="proven"/>, whose runs start at <paramref name="roots"/>, judged at every call.</summary>
    public static Judged Judge(IReadOnlyList<ProvenFunction> proven, IReadOnlyList<MirFunctionId> roots)
    {
        var requirements = new Requirements(proven, roots);
        var held = new List<Requirement>();
        for (var index = 0; index < proven.Count; index++)
        {
            held.AddRange(requirements.Held(index));
        }

        var unmet = new HashSet<MirStatement>(ReferenceEqualityComparer.Instance);
        var counted = new HashSet<MirStatement>(ReferenceEqualityComparer.Instance);
        foreach (var meeting in requirements._meetings)
        {
            if (meeting.Meets == Meets.Unmet)
            {
                unmet.Add(meeting.Requirement.Claim.Check);
            }

            if (meeting.Meets == Meets.Counted)
            {
                counted.Add(meeting.Requirement.Claim.Check);
            }
        }

        var required = new HashSet<MirStatement>(ReferenceEqualityComparer.Instance);
        var met = new HashSet<MirStatement>(ReferenceEqualityComparer.Instance);
        foreach (var requirement in held)
        {
            var check = requirement.Claim.Check;
            if (counted.Contains(check))
            {
                continue;
            }

            required.Add(check);
            if (!unmet.Contains(check))
            {
                met.Add(check);
            }
        }

        return new(held, requirements._meetings, required, met);
    }

    /// <summary>
    /// What the function at <paramref name="index"/> requires of its callers, once each call it makes is judged: its own
    /// claims and those it passes on, none when it takes no requirements.
    /// </summary>
    private List<Requirement> Held(int index)
    {
        if (_held[index] is { } held)
        {
            return held;
        }

        if (_holding[index])
        {
            throw new InvalidOperationException(
                $"compiler bug: {_proven[index].Function.Name.Label} takes requirements of its callers, yet lies on a call cycle");
        }

        _holding[index] = true;
        var function = _proven[index];
        var holds = new List<Requirement>();
        if (_takes[index])
        {
            holds.AddRange(function.Requirements);
        }

        var passing = new Dictionary<MirStatement, Dictionary<string, int>>(ReferenceEqualityComparer.Instance);
        foreach (var site in function.Sites)
        {
            if (!site.Reached || !_takes[site.Call.Callee.Index])
            {
                continue;
            }

            foreach (var requirement in Held(site.Call.Callee.Index))
            {
                if (Answer(index, site, requirement) is { } passed)
                {
                    Hold(holds, passing, passed);
                }
            }
        }

        _holding[index] = false;
        _held[index] = holds;
        return holds;
    }

    /// <summary>
    /// <paramref name="passed"/> held in <paramref name="holds"/> once per claim and shape of its term, as
    /// <paramref name="passing"/> places each: one of the same claim and shape already held, passed on at another call,
    /// takes the join of both terms, which holds wherever either does. So a function holds a summary of what its calls
    /// pass on, never one requirement per path.
    /// </summary>
    private static void Hold(List<Requirement> holds, Dictionary<MirStatement, Dictionary<string, int>> passing, Requirement passed)
    {
        var check = passed.Claim.Check;
        if (!passing.TryGetValue(check, out var shapes))
        {
            shapes = [];
            passing[check] = shapes;
        }

        var shape = passed.Value.Shape;
        if (!shapes.TryGetValue(shape, out var at))
        {
            shapes[shape] = holds.Count;
            holds.Add(passed);
            return;
        }

        var held = holds[at];
        holds[at] = held.Joined(passed);
    }

    /// <summary>
    /// <paramref name="requirement"/> judged at <paramref name="site"/> in the function at <paramref name="index"/>: the
    /// requirement it passes on to that function's callers, or null when it meets it or is reported.
    /// </summary>
    private Requirement? Answer(int index, CallSite site, Requirement requirement)
    {
        if (requirement.Value is not Term.Run { Check: not null } run)
        {
            return Answer(index, site, requirement, requirement.Value.Of(site.Passing).Integer);
        }

        var claim = run.Claimed(site.Passing);
        if (claim is { Fails: true })
        {
            var failed = claim.Values[^1];
            _meetings.Add(new(_proven[index].Function.Name.Label, site.Call.Source, requirement, KnownInteger.Of(new Interval(failed, failed), []), Meets.Fails));
            return null;
        }

        return Answer(index, site, requirement, run.Of(claim).Integer);
    }

    /// <summary>
    /// <paramref name="requirement"/> judged at <paramref name="site"/> in the function at <paramref name="index"/>,
    /// where the call knows its value as <paramref name="value"/>: met, passed on, or reported.
    /// </summary>
    private Requirement? Answer(int index, CallSite site, Requirement requirement, KnownInteger value)
    {
        var caller = _proven[index].Function.Name.Label;
        if (value.Range.Inside(requirement.Claim.Bound))
        {
            _meetings.Add(new(caller, site.Call.Source, requirement, value, Meets.Proven));
            return null;
        }

        var called = requirement.Value.Called(site.Passing);
        var passed = Requirement.Of(caller, requirement.Claim, called);
        if (!_takes[index] || passed is null)
        {
            _meetings.Add(new(caller, site.Call.Source, requirement, value, Unmet(site)));
            return null;
        }

        _meetings.Add(new(caller, site.Call.Source, requirement, value, Meets.PassedOn));
        return passed;
    }

    /// <summary>
    /// How <paramref name="site"/> leaves a requirement of its callee unmet: <see cref="Meets.Counted"/> where the call
    /// knows each argument as one word but some of the counts of levels its callee takes last, which no value the
    /// program passes decides, else <see cref="Meets.Unmet"/>.
    /// </summary>
    private Meets Unmet(CallSite site)
    {
        var callee = _proven[site.Call.Callee.Index].Function;
        var counted = false;
        for (var index = 0; index < callee.Parameters.Count; index++)
        {
            if (site.Passing.Of(index) is KnownInteger { Range: { Empty: false } range } && range.Lo == range.Hi)
            {
                continue;
            }

            if (index < callee.Parameters.Count - callee.Counts)
            {
                return Meets.Unmet;
            }

            counted = true;
        }

        if (!counted)
        {
            return Meets.Unmet;
        }

        return Meets.Counted;
    }

    /// <summary>
    /// The requirements every function holds, how each call meets each of its callee's, the checks of every claim that
    /// became a requirement, and of those the checks every call proves.
    /// </summary>
    public sealed record Judged(IReadOnlyList<Requirement> Requirements, IReadOnlyList<Meeting> Meetings, IReadOnlySet<MirStatement> Required,
        IReadOnlySet<MirStatement> Met);
}
