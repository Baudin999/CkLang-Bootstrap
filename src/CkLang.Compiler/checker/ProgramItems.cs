using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The items a program may declare so far: a function with a body, generic or not, a constant, a record, a data type,
/// an alias, a distinct type over a representation, an effect whose operations take no generics, a trait that composes
/// none, and an impl of a trait at named types or, with generics, at every instance of a generic type, and without a
/// `where`. Every item parses in every file; the others only a stdlib unit declares yet, and a program that writes one
/// is refused here.
/// </summary>
public sealed class ProgramItems : IHirItemVisitor<bool>
{
    private const string DeliveredHelp =
        "This compiler checks `fn`, `const`, `record`, `data`, `type`, `newtype Name = Type`, `effect`, `trait` and `impl` in a program so far.";

    private readonly ErrorSink _sink;

    private ProgramItems(ErrorSink sink)
    {
        _sink = sink;
    }

    /// <summary>Refuses <paramref name="item"/>, a program's, into <paramref name="sink"/> when it is not delivered in programs yet.</summary>
    public static void Require(HirItem item, ErrorSink sink) => item.Accept(new ProgramItems(sink));

    public bool VisitFn(HirFn fn) => RequireBody(fn);

    public bool VisitTrait(HirTrait trait) => RequireTrait(trait);

    public bool VisitImpl(HirImpl impl) => RequireImpl(impl);

    public bool VisitConst(HirConst constant) => true;

    /// <summary>A mock: each of its functions has a body, as a program's function has.</summary>
    public bool VisitMock(HirMock mock) => mock.Functions.All(RequireBody);

    public bool VisitRecordDecl(HirRecordDecl record) => true;

    public bool VisitData(HirData data) => true;

    public bool VisitEffect(HirEffect effect) => effect.Operations.All(RequireNoGenerics);

    public bool VisitLeaf(HirLeaf leaf) => Undelivered(leaf, "newtype", "a machine leaf");

    public bool VisitAlias(HirAlias alias) => true;

    public bool VisitDistinct(HirDistinct distinct) => true;

    public bool VisitNewtype(HirNewtype newtype) => Undelivered(newtype, "newtype", "a newtype the layout layer stores");

    public bool VisitOperator(HirOperatorDecl declaration) => Undelivered(declaration, "operator", "`operator`");

    /// <summary>A kind only a stdlib unit declares, <paramref name="what"/>, refused at the keyword it starts with.</summary>
    private bool Undelivered(HirItem item, string keyword, string what) =>
        throw Refuse.At(_sink, new HirSpan(item.Span.File, new TextSpan(item.Span.Span.Start, keyword.Length), false),
            $"{what} is not delivered in programs yet; only a stdlib unit declares it", DeliveredHelp);

    /// <summary>A trait composes none, and declares each method's signature alone: no generics and no body.</summary>
    private bool RequireTrait(HirTrait trait)
    {
        if (trait.Composes is { } composes)
        {
            throw Refuse.At(_sink, composes.Span, "a trait that composes another is not delivered in programs yet",
                "Declare the trait's methods in the trait itself.");
        }

        foreach (var method in trait.Methods)
        {
            RequireNoGenerics(method);
            if (method.Body is { } body)
            {
                throw Refuse.At(_sink, body.Span, $"the trait method `{method.Name.Text}` has a body",
                    "A trait declares each method's signature; its impls write the bodies.");
            }
        }

        return true;
    }

    private bool RequireImpl(HirImpl impl)
    {
        if (impl.Where is { } where)
        {
            throw Refuse.At(_sink, where.Span, where.Keyword,
                "an impl takes no `where`: one impl answers each trait at each type, and a type test on an arm specialises it",
                "Remove the `where`, and test the type where it matters, as in `| Some(t) where T is Area => …`.");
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
                "Write a function over named types, as in `fn add(a: Int, b: Int) -> Int = a + b`.");
        }

        return true;
    }

    private bool RequireBody(HirFn fn) => fn.Body is not null ? true : throw Refuse.At(_sink, fn.Span, fn.Name,
        $"`{fn.Name.Text}` has no body; a function without one is a Floor leaf, which only Floor.ckh declares",
        "Give it a body: a block, or `=` and an expression.");
}
