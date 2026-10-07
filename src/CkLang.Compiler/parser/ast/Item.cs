using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A top-level declaration in a source file.</summary>
public abstract class Item(SourceText file) : Node(file)
{
    public abstract void Accept(IItemVisitor visitor);
}
