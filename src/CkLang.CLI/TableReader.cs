using System.Buffers.Binary;
using System.Text;

namespace CkLang.CLI;

/// <summary>Reads the table front to back: each `.quad` as 8 bytes little-endian, each `.asciz` up to its zero byte.</summary>
public sealed class TableReader(byte[] bytes)
{
    private int _at;

    public bool More => _at < bytes.Length;

    public long Quad()
    {
        var value = BinaryPrimitives.ReadInt64LittleEndian(bytes.AsSpan(_at));
        _at += sizeof(long);
        return value;
    }

    public string Text()
    {
        var end = Array.IndexOf(bytes, (byte)0, _at);
        var text = Encoding.UTF8.GetString(bytes, _at, end - _at);
        _at = end + 1;
        return text;
    }
}
