using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The items a program may declare so far: a function with a body, generic or not, a constant, a record, a data type,
/// an alias, a distinct type over a representation, an effect whose operations take no generics, a trait that composes
/// none, and an impl of a trait at named types or, with generics, at every instance of a generic type, and without a
/// `where`. Every item parses in every file; the others only a stdlib unit declares yet, and a program that writes one
/// is refused here. A header is its module's public surface: it declares each function by its signature alone, and holds
/// no test and no impl, which a `.ck` file of its module holds.
/// </summary>
public sealed class ProgramItems : IHirItemVisitor<bool>
{
    private const string DeliveredHelp =
        "This compiler checks `fn`, `const`, `record`, `data`, `type`, `newtype Name = Type`, `effect`, `trait` and `impl` in a program so far.";

    private const string HeaderHelp =
        "A header declares its module's public surface: each function by its signature alone, as `fn area(shape: Shape) -> Int`; its bodies, tests, impls and mock belong in a `.ck` file of the module.";

    private readonly ErrorSink _sink;

    /// <summary>Whether the item is a header's.</summary>
    private readonly bool _header;

    private ProgramItems(ErrorSink sink, bool header)
    {
        _sink = sink;
        _header = header;
    }

    /// <summary>
    /// Refuses <paramref name="item"/>, an item of the program, of a header when <paramref name="header"/>, into
    /// <paramref name="sink"/> when it is not delivered in programs yet, or when a header cannot hold it.
    /// </summary>
    public static void Require(HirItem item, bool header, ErrorSink sink) => item.Accept(new ProgramItems(sink, header));

    public bool VisitFn(HirFn fn)
    {
        if (_header)
        {
            return RequireSignature(fn);
        }

        return RequireBody(fn);
    }

    public bool VisitTrait(HirTrait trait) => RequireTrait(trait);

    public bool VisitImpl(HirImpl impl) => RequireImpl(impl);

    public bool VisitConst(HirConst constant) => true;

    public bool VisitConfig(HirConfig config) => true;

    /// <summary>A mock, which a header cannot hold: each of its functions has a body, as a program's function has.</summary>
    public bool VisitMock(HirMock mock)
    {
        if (_header)
        {
            throw Refuse.At(_sink, Keyword(mock, "mock"), "a header holds no mock", HeaderHelp, ErrorCodes.NotInHeader);
        }

        return mock.Functions.All(RequireBody);
    }

    public bool VisitRecordDecl(HirRecordDecl record) => true;

    public bool VisitData(HirData data) => true;

    public bool VisitEffect(HirEffect effect) => effect.Operations.All(RequireNoGenerics);

    public bool VisitLeaf(HirLeaf leaf) => Undelivered(leaf, "newtype", "a machine leaf");

    public bool VisitAlias(HirAlias alias) => true;

    public bool VisitDistinct(HirDistinct distinct) => true;

    public bool VisitNewtype(HirNewtype newtype) => Undelivered(newtype, "newtype", "a newtype the layout layer stores");

    /// <summary>The state of an actor, which a header cannot hold: the actor belongs in a `.ck` file of its module.</summary>
    public bool VisitState(HirState state)
    {
        if (_header)
        {
            throw Refuse.At(_sink, state.Span, "a header holds no actor", HeaderHelp, ErrorCodes.NotInHeader);
        }

        return true;
    }

    public bool VisitOperator(HirOperatorDecl declaration) => Undelivered(declaration, "operator", "`operator`");

    /// <summary>A kind only a stdlib unit declares, <paramref name="what"/>, refused at the keyword it starts with.</summary>
    private bool Undelivered(HirItem item, string keyword, string what) =>
        throw Refuse.At(_sink, Keyword(item, keyword),
            $"{what} is not delivered in programs yet; only a stdlib unit declares it", DeliveredHelp, ErrorCodes.NotDelivered);

    /// <summary>A trait composes none, and declares each method's signature alone: no generics and no body.</summary>
    private bool RequireTrait(HirTrait trait)
    {
        if (trait.Composes is { } composes)
        {
            throw Refuse.At(_sink, composes.Span, "a trait that composes another is not delivered in programs yet",
                "Declare the trait's methods in the trait itself.", ErrorCodes.NotDelivered);
        }

        foreach (var method in trait.Methods)
        {
            RequireNoGenerics(method);
            if (method.Body is { } body)
            {
                throw Refuse.At(_sink, body.Span, $"the trait method `{method.Name.Text}` has a body",
                    "A trait declares each method's signature; its impls write the bodies.", ErrorCodes.TraitMethodBody);
            }
        }

        return true;
    }

    private bool RequireImpl(HirImpl impl)
    {
        if (_header)
        {
            throw Refuse.At(_sink, Keyword(impl, "impl"), "a header holds no impl", HeaderHelp, ErrorCodes.NotInHeader);
        }

        if (impl.Where is { } where)
        {
            throw Refuse.At(_sink, where.Span, where.Keyword,
                "an impl takes no `where`: one impl answers each trait at each type, and a type test on an arm specialises it",
                "Remove the `where`, and test the type where it matters, as in `| Some(t) where T is Area => …`.", ErrorCodes.ImplWhere);
        }

        foreach (var method in impl.Methods)
        {
            RequireNoGenerics(method);
            RequireBody(method);
        }

        return true;
    }

    private bool RequireNoGenerics(HirFn fn)
    {
        var signature = fn.Signature;
        if ((signature.Generics?.Open ?? signature.Where?.Keyword) is { } first)
        {
            throw Refuse.At(_sink, fn.Span, first,
                $"`{fn.Name.Text}` declares generics or a `where` clause, which are not delivered in programs yet",
                "Write a function over named types, as in `fn add(a: Int, b: Int) -> Int = a + b`.", ErrorCodes.NotDelivered);
        }

        return true;
    }

    private bool RequireBody(HirFn fn) => fn.Body is not null ? true : throw Refuse.At(_sink, fn.Span, fn.Name,
        $"`{fn.Name.Text}` has no body; a function without one is a signature its module's header declares, or a Floor leaf, which only Floor.ckh declares",
        "Give it a body: a block, or `=` and an expression.", ErrorCodes.FnWithoutBody);

    /// <summary>A header's function is a signature alone: no test, and no body.</summary>
    private bool RequireSignature(HirFn fn)
    {
        if (fn.Test)
        {
            throw Refuse.At(_sink, Keyword(fn, "test"), $"a header holds no test, and `{fn.Name.Text}` is one", HeaderHelp, ErrorCodes.NotInHeader);
        }

        if (fn.Body is { } body)
        {
            throw Refuse.At(_sink, body.Span, $"the header declares `{fn.Name.Text}` with a body", HeaderHelp, ErrorCodes.NotInHeader);
        }

        return true;
    }

    /// <summary>The keyword <paramref name="keyword"/> that <paramref name="item"/> starts with.</summary>
    private static HirSpan Keyword(HirItem item, string keyword) => new(item.Span.File, new TextSpan(item.Span.Span.Start, keyword.Length), false);
}
