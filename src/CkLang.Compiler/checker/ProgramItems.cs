using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The items a program may declare so far: a function with a body, generic or not, its guards floor types, a constant, a record,
/// a data type, an effect whose operations take no generics, a trait that composes none, and an impl of a trait at
/// named types. Every item parses in every file; the others only a stdlib unit declares yet, and a program that writes
/// one is refused here.
/// </summary>
public sealed class ProgramItems(IReadOnlySet<string> traits) : IItemVisitor
{
    private const string DeliveredHelp = "This compiler checks `fn`, `const`, `record`, `data`, `effect`, `trait` and `impl` in a program so far.";

    public void Require(IEnumerable<SourceFile> files)
    {
        foreach (var item in files.SelectMany(file => file.Items))
        {
            item.Accept(this);
        }
    }

    void IItemVisitor.VisitFn(FnDecl fn)
    {
        RequireTypeGuards(fn);
        RequireBody(fn);
    }

    void IItemVisitor.VisitTrait(TraitDecl trait) => RequireTrait(trait);

    void IItemVisitor.VisitImpl(ImplDecl impl) => RequireImpl(impl);

    void IItemVisitor.VisitConst(ConstDecl constant) => Delivered();

    void IItemVisitor.VisitRecord(RecordDecl record) => Delivered();

    void IItemVisitor.VisitData(DataDecl data) => Delivered();

    void IItemVisitor.VisitEffect(EffectDecl effect) => effect.Operations.ToList().ForEach(RequireNoGenerics);

    void IItemVisitor.VisitLeaf(LeafDecl leaf) => Undelivered(leaf);

    void IItemVisitor.VisitAlias(AliasDecl alias) => Undelivered(alias);

    void IItemVisitor.VisitNewtype(NewtypeDecl newtype) => Undelivered(newtype);

    void IItemVisitor.VisitOperator(OperatorDecl declaration) => Undelivered(declaration);

    /// <summary>A kind delivered in programs whole: nothing in it is refused here, and the checker reads it.</summary>
    private static void Delivered()
    {
    }

    private static void Undelivered(Item item)
    {
        var keyword = item.Tokens().First();
        throw new DiagnosticException(item.File, keyword.Span,
            $"`{keyword.Text}` is not delivered in programs yet; only a stdlib unit declares it", DeliveredHelp);
    }

    /// <summary>A trait composes none, and declares each method's signature alone: no generics and no body.</summary>
    private static void RequireTrait(TraitDecl trait)
    {
        if (trait.Composes is { } composes)
        {
            throw new DiagnosticException(trait.File, composes.Span, "a trait that composes another is not delivered in programs yet",
                "Declare the trait's methods in the trait itself.");
        }

        foreach (var method in trait.Methods)
        {
            RequireNoGenerics(method);
            if (method.Body is { } body)
            {
                throw new DiagnosticException(body.File, body.Span, $"the trait method `{method.Name.Text}` has a body",
                    "A trait declares each method's signature; its impls write the bodies.");
            }
        }
    }

    private static void RequireImpl(ImplDecl impl)
    {
        if (impl.Generics is { } generics)
        {
            throw new DiagnosticException(impl.File, generics.Span, "an impl with generics, as in `impl<T>`, is not delivered in programs yet",
                "Implement the trait at named types, as in `impl Double<Int>`.");
        }

        foreach (var method in impl.Methods)
        {
            RequireNoGenerics(method);
            RequireBody(method);
        }
    }

    private static void RequireNoGenerics(FnDecl fn)
    {
        var signature = fn.Signature;
        if ((signature.Generics?.Open ?? signature.Where?.Keyword) is { } first)
        {
            throw new DiagnosticException(fn.File, first.Span,
                $"`{fn.Name.Text}` declares generics or a `where` clause, which are not delivered in programs yet",
                "Write a function over named types, as in `fn add(a: Int, b: Int) -> Int = a + b`.");
        }
    }

    /// <summary>A guard lists types: a trait in one, as `where T is Show`, is the next vertical.</summary>
    private void RequireTypeGuards(FnDecl fn)
    {
        var types = (fn.Signature.Where?.Guards ?? []).SelectMany(guard => guard.Types.Select(member => member.Type));
        if (types.FirstOrDefault(type => traits.Contains(type.Name.Text)) is { } trait)
        {
            throw new DiagnosticException(trait.File, trait.Span,
                $"`{fn.Name.Text}` guards a type parameter with the trait `{trait.Name.Text}`, and trait guards are the next vertical: not delivered in programs yet",
                "Guard with floor types joined by `or`, as in `where T is i32 or i64`.");
        }
    }

    private static void RequireBody(FnDecl fn)
    {
        if (fn.Body is null)
        {
            throw new DiagnosticException(fn.File, fn.Name.Span,
                $"`{fn.Name.Text}` has no body; a function without one is a Floor leaf, which only Floor.ckh declares",
                "Give it a body: a block, or `=` and an expression.");
        }
    }
}
