using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves a call's path: `Module::function` to a function any module of the project declares, and
/// `Effect::operation` to the function of the module that provides the effect, chosen at compile time. An effect's name
/// is looked up before a module's, so `Quad::four` in a project whose `mod Quad` declares `effect Quad` is the operation.
/// </summary>
public sealed class Paths(IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> modules, Effects effects, BoundNames bound)
{
    public ResolvedCall Resolve(PathExpression path, IReadOnlyList<Expression> arguments)
    {
        var owner = path.Segments[0].Name;
        if (!effects.Declares(owner.Text) && !modules.ContainsKey(owner.Text))
        {
            throw new DiagnosticException(path.File, owner.Span, $"cannot find module or effect `{owner.Text}`",
                "Name a module of this project, or an effect one of its modules declares. A folder is not a namespace.");
        }

        if (path.Segments is not [_, var member])
        {
            throw new DiagnosticException(path.File, path.Span, $"`{path.File.Slice(path.Span)}` names no function",
                "A call's path is `Module::function` or `Effect::operation`.");
        }

        if (!effects.Declares(owner.Text))
        {
            bound.Module(owner, owner.Text);
            var function = Function(owner.Text, member);
            bound.Settle(member.Name, function.Name);
            return new ResolvedCall(function, null, arguments, 0);
        }

        effects.Bind(owner);
        effects.RequireOperation(owner.Text, member);
        var provider = effects.Provider(owner.Text, path);
        return new ResolvedCall(Function(provider, member), new Provided(owner.Text, provider), arguments, 0);
    }

    private FnDecl Function(string module, PathSegment member) =>
        FunctionDeclarations.Named(modules[module], member.Name.Text)
        ?? throw new DiagnosticException(member.File, member.Name.Span, $"the module `{module}` declares no function `{member.Name.Text}`",
            "Call a function the module declares.");
}
