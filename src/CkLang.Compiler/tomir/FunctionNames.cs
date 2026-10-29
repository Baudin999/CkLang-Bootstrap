using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Where the source declares every function of a program, one name per declaration: its unit, its module, the impl of
/// its module it is a method of, counted from 0 in source order across the module's files, the trait that impl answers
/// as the source writes it, and its own name.
/// </summary>
public sealed class FunctionNames
{
    private readonly Dictionary<HirFn, MirFunctionName> _names = new(ReferenceEqualityComparer.Instance);

    public FunctionNames(HirProgram program)
    {
        Name(program.Stdlib, inStdlib: true);
        Name(program.Files, inStdlib: false);
    }

    public MirFunctionName Of(HirFn function) => _names[function];

    private void Name(IReadOnlyList<HirFile> files, bool inStdlib)
    {
        var impls = new Dictionary<string, int>();
        foreach (var file in files)
        {
            var module = file.Module.Name.Text;
            foreach (var item in file.Items)
            {
                if (item is HirFn function)
                {
                    _names[function] = new(inStdlib, module, null, null, function.Name.Text);
                }
                else if (item is HirImpl impl)
                {
                    var index = impls.GetValueOrDefault(module);
                    impls[module] = index + 1;
                    var trait = impl.Span.File.Slice(impl.Trait.Span.Span);
                    foreach (var method in impl.Methods)
                    {
                        _names[method] = new(inStdlib, module, index, trait, method.Name.Text);
                    }
                }
            }
        }
    }
}
