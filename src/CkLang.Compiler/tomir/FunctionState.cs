using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// What the checker settled for one function instance, read in the instance's terms: tomir's one door to the checked
/// program. A type parameter reads as the type the instance pins it to.
/// </summary>
public sealed class FunctionState(CheckedProgram program, FunctionInstance instance)
{
    /// <summary>The stdlib's Int, which a loop's counter and a list's live length are.</summary>
    public IntegerType Int => program.Int;

    /// <summary>The stdlib's Bool, which a comparison answers.</summary>
    public CkType Bool => program.Bool;

    /// <summary>The concrete type of <paramref name="expression"/> in this instance.</summary>
    public CkType TypeOf(HirExpression expression) => instance.Concrete(program.TypeOf(expression));

    /// <summary>The concrete type the local <paramref name="local"/> holds in this instance.</summary>
    public CkType StoredOf(HirNode local) => instance.Concrete(program.StoredOf(local));

    /// <summary>The concrete type the function returns in this instance.</summary>
    public CkType Result => instance.Concrete(program.Read(instance.Function.Signature.Result));

    /// <summary>The concrete type of each parameter of <paramref name="callee"/>, in order, in that instance.</summary>
    public IReadOnlyList<CkType> Parameters(FunctionInstance callee) =>
        [.. callee.Function.Signature.Parameters.Parameters.Select(parameter => callee.Concrete(program.StoredOf(parameter)))];

    /// <summary>The variant <paramref name="pattern"/> names, as it is in this instance, or null.</summary>
    public CheckedRecord? Variant(HirPattern pattern) => Record(program.Read(pattern.Variant));

    /// <summary>The variant the field read <paramref name="field"/> reaches through, as it is in this instance, or null.</summary>
    public CheckedRecord? Through(HirField field) => Record(program.Read(field.Through));

    /// <summary>The variant <paramref name="expression"/> builds, as it is in this instance, or null.</summary>
    public CheckedRecord? Built(HirExpression expression) => Record(program.Built(expression));

    /// <summary>The leaf the operator application <paramref name="apply"/> reaches, at its concrete types in this instance.</summary>
    public ResolvedOperator Operator(HirApply apply)
    {
        var resolved = program.Read(apply.Resolved)!;
        return resolved with { At = instance.Concrete(resolved.At), Result = instance.Concrete(resolved.Result) };
    }

    /// <summary>Whether the subject of <paramref name="match"/> is known in this instance, with the arm it takes.</summary>
    public bool Picks(HirMatch match, out HirMatchArm? taken) => program.Picks(match, out taken, instance.Concrete);

    /// <summary>Whether <paramref name="block"/> runs in this instance, by the checker's one rule; a block that does not is dead here.</summary>
    public bool Runs(HirBlock block) => program.Runs(block, instance.Concrete);

    /// <summary>Whether <paramref name="choice"/> takes a branch the checker knows, with the branch and the `is` test that decided it.</summary>
    public bool Picks(HirIf choice, out HirBlock? taken, out HirTypeTest? decided) => program.Picks(choice, out taken, out decided);

    /// <summary>Whether <paramref name="test"/> holds in this instance, or null where only the running program knows.</summary>
    public bool? Decides(HirTypeTest test) => program.Decides(test, TypeOf(test.Subject));

    /// <summary>Whether <paramref name="pattern"/> narrows a type parameter rather than naming a variant.</summary>
    public bool Narrows(HirPattern pattern) => program.Narrower(pattern) is not null;

    /// <summary>The value the checker knows <paramref name="expression"/> holds, or null.</summary>
    public Int128? Known(HirExpression expression) => expression.Accept(program.Known);

    /// <summary>The bytes the checker decoded from the string literal <paramref name="text"/>.</summary>
    public byte[] Bytes(HirString text) => program.Read(text.Bytes)!;

    /// <summary>The N of `while&lt;N&gt;`, which the checker knows.</summary>
    public Int128 Most(HirWhile head) => program.Read(head.Most)!.Value;

    /// <summary>The N of `for i in N`, which the checker knows, or null for a `for` over a list.</summary>
    public Int128? Most(HirOver head) => program.Read(head.Most);

    /// <summary>Whether a write in the body of the `mut for` <paramref name="head"/> may change the shape of the list it walks.</summary>
    public bool Reshapes(HirOver head) => program.Read(head.Reshapes);

    /// <summary>The list whose live length <paramref name="call"/>, a `xs.len()`, reads, or null for any other call.</summary>
    public HirExpression? Length(HirCall call) => program.Read(call.Length);

    /// <summary>The site the checker resolved for <paramref name="call"/> in this instance, or null where it read none.</summary>
    public CallSite? Site(HirCall call) => program.Calls.Site(call, instance.Types);

    /// <summary>The instance <paramref name="site"/> reaches from this instance, at the types the checker pins its callee to here.</summary>
    public FunctionInstance Callee(CallSite site) => new(site.Callee, program.Calls.Pinned(site, instance.Types));

    /// <summary>The binding the local <paramref name="name"/> refers to, which the checker resolved.</summary>
    public HirNode Binding(HirName name) => Named.Local(Named.Of(name, program.Phase))!;

    /// <summary>
    /// The local a write of <paramref name="name"/> writes, which the checker resolved: its binding, or, for the element a
    /// `mut for` walks, the local the list it walks is rooted in. Null for a name of no local.
    /// </summary>
    public HirNode? Written(HirName name) =>
        Named.Local(Named.Of(name, program.Phase)) is var local && local is HirLoopVariable variable && program.Read(variable.Walks) is { } list
            ? Binding(list)
            : local;

    /// <summary>The local <paramref name="write"/> writes, which the checker resolved.</summary>
    public HirNode Written(HirWriting write) => Binding(program.Read(write.Root));

    /// <summary>
    /// The record or variant <paramref name="declared"/>, which the checker named in the function, as it is here: a
    /// variant of `Option&lt;T&gt;` the variant of the instance of `Option` it is at; null for null.
    /// </summary>
    private CheckedRecord? Record(CheckedRecord? declared) =>
        declared is null ? null : program.Records.Find((RecordType)instance.Concrete(declared.Type));
}
