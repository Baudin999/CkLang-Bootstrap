using CkLang.Book;

const string usage = "usage: ckbook <book> <output> [--download <archive file> --commit <hash>]";

if (args.Length != 2 && args.Length != 6)
{
    Console.Error.WriteLine(usage);
    return 2;
}

var book = args[0];
var output = args[1];
if (!File.Exists(Path.Combine(book, "src", "SUMMARY.md")))
{
    Console.Error.WriteLine($"ckbook: {book} holds no src/SUMMARY.md");
    return 1;
}

Download? download = null;
if (args.Length == 6)
{
    if (args[2] != "--download" || args[4] != "--commit")
    {
        Console.Error.WriteLine(usage);
        return 2;
    }

    download = new Download(args[3], args[5]);
}

Site.Render(book, output, download);
Console.WriteLine($"ckbook: the site is in {output}");
return 0;
