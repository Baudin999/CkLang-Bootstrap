using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>
/// A `newtype` that is not a machine leaf, by its name and the traits its `composes` clause names. Its
/// representation is not read: String and List are stored the way the layout layer says.
/// </summary>
public sealed record NewtypeDecl(SourceText File, Token Name, IReadOnlyList<Token> Composes) : StdlibItem(File, Name);
