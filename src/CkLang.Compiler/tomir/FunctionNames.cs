using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// What every function of a program is, one name per declaration: its unit, its module, the impl of its module it is a
/// method of, counted from 0 in source order across the module's files, the trait that impl answers as the source
/// writes it, and its own name. A function outside the module of `main`, the program's first root, is labelled under
/// its module. A lambda is counted from 1 in source order among the lambdas its function holds, those inside another
/// lambda among them. An instance adds what makes it one: its types, as they print, the functions passed to it, and its
/// depth. A lambda's instance adds, after the lambda, the functions passed to its own parameters and to those of the
/// lambdas around it that it reads. A function of a mock is named under its module, as `StdioConsole::mock.line`, and
/// an instance a test's run calls that reaches a mock is marked so, apart from the instance the run `main` starts calls.
/// </summary>
public sealed class FunctionNames
{
    /// <summary>What a function of a mock is labelled under in its module, as the source reads it: `StdioConsole::mock.line`.</summary>
    private const string MockPart = "mock.";

    private readonly Dictionary<HirFn, MirFunctionName> _names = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirLambda, int> _lambdas = new(ReferenceEqualityComparer.Instance);

    /// <summary>The names of the stdlib's own units, named once for every program, which this one reads.</summary>
    private readonly IReadOnlyDictionary<HirFn, MirFunctionName> _stdlib;

    /// <summary>
    /// The names of every function of <paramref name="program"/>, whose first root is <paramref name="main"/>, over
    /// <paramref name="stdlib"/>, the names of the stdlib's units it extends: the stdlib's units it holds itself, its
    /// providers, and its own files.
    /// </summary>
    public FunctionNames(IReadOnlyDictionary<HirFn, MirFunctionName> stdlib, HirProgram program, HirFn main)
    {
        _stdlib = stdlib;
        var module = program.Sources.First(file => file.Items.Contains(main)).Module.Declares.Value.Name;
        Name(program.Units, inStdlib: true, module, _names);
        Name(program.Sources, inStdlib: false, module, _names);
    }

    /// <summary>
    /// The name of every function of <paramref name="stdlib"/>, the stdlib's program, named once for every program that
    /// extends it, and read by each of them at once, so never written again.
    /// </summary>
    public static IReadOnlyDictionary<HirFn, MirFunctionName> Stdlib(HirProgram stdlib)
    {
        var names = new Dictionary<HirFn, MirFunctionName>(ReferenceEqualityComparer.Instance);
        Name(stdlib.Units, inStdlib: true, main: null, names);
        return names;
    }

    /// <summary>
    /// The name of <paramref name="instance"/>: its declaration's, its lambda's when it is one, at its types, the
    /// instances passed to its function's parameters and to a lambda's, and its depth.
    /// </summary>
    public MirFunctionName Of(FunctionInstance instance) => Of(instance.Function, instance.Lambda) with
    {
        Types = [.. instance.Types.Select(type => type.ToString())],
        Parts = DataType.PartsOf(TypeResolver.TypeParameters(instance.Function)),
        Passed = Passed(instance, instance.Function.Signature.Parameters.Parameters),
        Called = Passed(instance, instance.Held.OfType<HirLambdaParameter>()),
        Depth = instance.Depth,
        Mocked = instance.Mocked,
    };

    /// <summary>The name of each instance <paramref name="instance"/> holds for one of <paramref name="parameters"/>, in order.</summary>
    private IReadOnlyList<MirFunctionName> Passed(FunctionInstance instance, IEnumerable<HirLocalParameter> parameters) =>
        [.. parameters.Select(instance.Bound).OfType<FunctionInstance>().Select(Of)];

    /// <summary>The name of <paramref name="lambda"/>, written in <paramref name="function"/>, or of the function itself when null.</summary>
    public MirFunctionName Of(HirFn function, HirLambda? lambda)
    {
        if (!_names.TryGetValue(function, out var name))
        {
            name = _stdlib[function];
        }

        if (lambda is null)
        {
            return name;
        }

        return name with { Lambda = Counted(function, lambda) };
    }

    /// <summary>
    /// The number of <paramref name="lambda"/> among the lambdas of <paramref name="function"/>, which are counted the
    /// first time one of them is named: a program names the lambdas of the few functions it reaches, of all it
    /// declares.
    /// </summary>
    private int Counted(HirFn function, HirLambda lambda)
    {
        if (_lambdas.TryGetValue(lambda, out var counted))
        {
            return counted;
        }

        var lambdas = new List<HirLambda>();
        Lambdas(function, lambdas);
        for (var index = 0; index < lambdas.Count; index++)
        {
            _lambdas[lambdas[index]] = index + 1;
        }

        return _lambdas[lambda];
    }

    /// <summary>
    /// Names into <paramref name="names"/> every function <paramref name="files"/> declare, each labelled under its
    /// module unless it is of <paramref name="main"/>'s, outside the stdlib.
    /// </summary>
    private static void Name(IReadOnlyList<HirFile> files, bool inStdlib, string? main, Dictionary<HirFn, MirFunctionName> names)
    {
        var impls = new Dictionary<string, int>();
        foreach (var file in files)
        {
            var module = file.Module.Declares.Value.Name;
            foreach (var item in file.Items)
            {
                if (item is HirFn function)
                {
                    Name(names, main, function, new(inStdlib, module, null, null, function.Name.Text));
                }
                else if (item is HirMock mock)
                {
                    foreach (var answer in mock.Functions)
                    {
                        Name(names, main, answer, new(inStdlib, module, null, null, $"{MockPart}{answer.Name.Text}"));
                    }
                }
                else if (item is HirImpl impl)
                {
                    var index = impls.GetValueOrDefault(module);
                    impls[module] = index + 1;
                    var trait = impl.Written;
                    foreach (var method in impl.Methods)
                    {
                        Name(names, main, method, new(inStdlib, module, index, trait, Overloaded(impl, method)));
                    }
                }
            }
        }
    }

    /// <summary>The name of <paramref name="method"/>, which its arity follows, `clear/2`, when its impl writes the name at another arity too.</summary>
    private static string Overloaded(HirImpl impl, HirFn method) => impl.Methods.Count(other => other.Name.Text == method.Name.Text) > 1
        ? $"{method.Name.Text}/{method.Signature.Parameters.Parameters.Count}"
        : method.Name.Text;

    private static void Name(Dictionary<HirFn, MirFunctionName> names, string? main, HirFn function, MirFunctionName name) =>
        names[function] = name with { Qualified = name.InStdlib || name.Module != main };

    /// <summary>Adds to <paramref name="into"/> the lambdas <paramref name="node"/> holds, in source order, each before those inside it.</summary>
    private static void Lambdas(HirNode node, List<HirLambda> into)
    {
        foreach (var child in node.Children)
        {
            if (child is HirLambda lambda)
            {
                into.Add(lambda);
            }

            Lambdas(child, into);
        }
    }
}
