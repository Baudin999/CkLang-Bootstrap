using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>One stdlib unit as the reader took it: its module and the declarations it read.</summary>
public sealed record StdlibUnit(SourceText File, Token Module, IReadOnlyList<StdlibItem> Items)
{
    public IEnumerable<T> All<T>()
        where T : StdlibItem => Items.OfType<T>();
}
