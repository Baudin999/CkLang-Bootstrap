using System.Text.Json.Serialization;
using CkLang.Compiler.Lexer;

namespace CkLang.IDE.Server;

/// <summary>The project's folder, by its name, and every file the page lists, by its path in it.</summary>
public sealed record TreeView(string Name, IReadOnlyList<string> Files);

/// <summary>
/// What the lexer reads of a text: the name of each <see cref="HighlightClass"/> by its number, then three numbers per
/// highlight, its start and end offsets and its class, flat, so the page applies them without a step per object; or
/// no highlights and the lexer's refusal among the diagnostics.
/// </summary>
public sealed record LexView(IReadOnlyList<string> Classes, IReadOnlyList<int> Highlights, bool Refused, IReadOnlyList<DiagnosticView> Diagnostics);

/// <summary>What the last full compile reported: whether its sink holds nothing but warnings, and every diagnostic of it.</summary>
public sealed record CompileView(bool Clean, IReadOnlyList<DiagnosticView> Diagnostics);

/// <summary>The JSON the IDE answers, written at build time so it needs no reflection.</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase, UseStringEnumConverter = true)]
[JsonSerializable(typeof(TreeView))]
[JsonSerializable(typeof(LexView))]
[JsonSerializable(typeof(CompileView))]
[JsonSerializable(typeof(MemoryView))]
internal sealed partial class IdeJson : JsonSerializerContext;
