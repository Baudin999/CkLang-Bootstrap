using System.Globalization;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// What a function is: where the source declares it, in a unit of the stdlib or a module of the project, the module's
/// name, the impl it is a method of, counted from 0 in source order across the module's files, or null for a function
/// of the module, the trait that impl answers as the source writes it, as `Area&lt;Rect&gt;`, or null for a function of
/// the module, its own name, and whether its label names its module, as one outside the entry's module does; then
/// what makes it this instance of its declaration: the concrete type each of its type parameters stands for, spelled
/// by what it is, and the function passed for each of its parameters of type `Fn`, in order. A lambda is counted from 1 in source order among the lambdas its function holds in <see cref="Lambda"/>, and
/// is the lambda of the function at <see cref="Types"/>; null for a function. A lambda's instance holds in
/// <see cref="Called"/> the function passed for each parameter of type `Fn` of its own, and of a lambda around it that
/// it reads. The instance a test's run calls whose calls reach a mock is <see cref="Mocked"/>, apart from the one the
/// run `main` starts calls.
/// </summary>
public sealed record MirFunctionName(bool InStdlib, string Module, int? Impl, string? Trait, string Name)
{
    private const string PathJoiner = "::";
    private const string LambdaPart = ".lambda";
    private const string DepthMarker = "#";
    private const string SlotJoiner = "_";
    private const string MockedPart = ".mocked";

    public bool Qualified { get; init; }

    public IReadOnlyList<string> Types { get; init; } = [];

    /// <summary>The part each of <see cref="Types"/> gives, a value parameter's name, as `n` of `front&lt;n: 5&gt;`, or null for a type parameter.</summary>
    public IReadOnlyList<string?> Parts { get; init; } = [];

    public IReadOnlyList<MirFunctionName> Passed { get; init; } = [];

    public IReadOnlyList<MirFunctionName> Called { get; init; } = [];

    public int? Lambda { get; init; }

    public int Depth { get; init; } = 1;

    /// <summary>Whether it is the instance a test's run calls, whose calls below reach a mock; spelled last before its depth, as `greet.mocked`.</summary>
    public bool Mocked { get; init; }

    /// <summary>
    /// The one label of the function, in every report: its name, or an impl's method under the trait its impl answers,
    /// `Area&lt;Rect&gt;::area`, under its module when it is <see cref="Qualified"/>, `Util::double`, as
    /// <see cref="Spelled"/> spells the rest.
    /// </summary>
    public string Label => Spelled(Declared);

    /// <summary>
    /// The label of the slot of <paramref name="local"/> in the function's frame, its label and the local's name, as
    /// `count&lt;isOdd&gt;_n`, the depth marked after the name, as `wrap&lt;main.lambda1&gt;_n#2`.
    /// </summary>
    public string Slot(string local) => $"{Unmarked(Declared)}{SlotJoiner}{local}{Marker}";

    private static string Declared(MirFunctionName name)
    {
        var declared = name.Trait is { } trait ? $"{trait}{PathJoiner}{name.Name}" : name.Name;
        return name.Qualified ? $"{name.Module}{PathJoiner}{declared}" : declared;
    }

    /// <summary>
    /// The function as <paramref name="declared"/> spells its declaration, followed by what makes it this instance: its
    /// types, each value parameter's named by its part as every type spells it, then the functions passed to it, each
    /// spelled the same way, as `keep&lt;Point&gt;`, `front&lt;n: 5&gt;`, `count&lt;isOdd&gt;`
    /// or `count&lt;main.lambda1&gt;`; a lambda follows its function, at the function's types, as `main.lambda1`, and
    /// the functions passed to its own parameters follow it, as `main.lambda1&lt;give&gt;`. A depth past 1 is marked
    /// last, as `wrap&lt;wrap&lt;main.lambda1&gt;.lambda1&gt;#2`.
    /// </summary>
    public string Spelled(Func<MirFunctionName, string> declared) => $"{Unmarked(declared)}{Marker}";

    /// <summary>The marker of a mocked instance, `.mocked`, then the depth's, `#2`, or nothing at depth 1.</summary>
    private string Marker
    {
        get
        {
            var mocked = Mocked ? MockedPart : string.Empty;
            if (Depth == 1)
            {
                return mocked;
            }

            return $"{mocked}{DepthMarker}{Depth.ToString(CultureInfo.InvariantCulture)}";
        }
    }

    /// <summary>The function as <see cref="Spelled"/> spells it, without the marker of its depth.</summary>
    private string Unmarked(Func<MirFunctionName, string> declared)
    {
        var instance = Instance(declared(this), Parts, [.. Types, .. Passed.Select(passed => passed.Spelled(declared))]);
        if (Lambda is not { } lambda)
        {
            return instance;
        }

        var written = $"{instance}{LambdaPart}{lambda.ToString(CultureInfo.InvariantCulture)}";
        return Instance(written, [], [.. Called.Select(called => called.Spelled(declared))]);
    }

    /// <summary>
    /// <paramref name="declared"/> at <paramref name="arguments"/>, each named by its part of <paramref name="parts"/>
    /// where it has one, as <see cref="TypeSpelling.Applied"/>
    /// spells every type, or alone when there are none.
    /// </summary>
    private static string Instance(string declared, IReadOnlyList<string?> parts, IReadOnlyList<string> arguments)
    {
        if (arguments.Count == 0)
        {
            return declared;
        }

        return TypeSpelling.Applied(declared, parts, arguments);
    }
}
