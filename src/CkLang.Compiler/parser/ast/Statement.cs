using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A statement inside a block.</summary>
public abstract class Statement(SourceText file) : Node(file)
{
    public abstract void Accept(IStatementVisitor visitor);
}
