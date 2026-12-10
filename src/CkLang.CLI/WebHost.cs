using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Text;

namespace CkLang.CLI;

/// <summary>
/// The host a program's web actors answer HTTP through, until the program speaks HTTP itself: it listens on the port
/// the config writes, on the loopback, and hands each request to the program as the record PipeTransport.ck reads from
/// its standard input, then answers with the record the program writes to its standard output. The host owns the
/// socket and HTTP; the program owns the routing and the answer. It holds one request in flight at a time, since the
/// record carries no id to match an answer to its request.
/// <code>
/// request:  [verb: 0 for GET] [path length] [path, 64 bytes, zero-padded]
/// response: [status, low byte] [status, high byte] [body length] [body, 64 bytes, zero-padded]
/// </code>
/// A method other than GET is answered 501 by the host, and a path longer than 64 bytes 414: the record carries
/// neither. A program that ends before it answers is answered 502.
/// </summary>
public sealed class WebHost : IDisposable
{
    /// <summary>The bytes of a path or a body the records carry.</summary>
    public const int TextBytes = 64;

    private const int RequestBytes = TextBytes + 2;
    private const int ResponseBytes = TextBytes + 3;
    private const byte Get = 0;
    private const string Loopback = "127.0.0.1";

    /// <summary>The port each web test binds, so two at once never meet: a process runs one host at a time.</summary>
    private static readonly SemaphoreSlim Bound = new(1, 1);

    private readonly Process _program;
    private readonly HttpListener _listener;

    private WebHost(Process program, HttpListener listener)
    {
        _program = program;
        _listener = listener;
    }

    /// <summary>The address the host listens on.</summary>
    public static string Address(int port) => string.Create(CultureInfo.InvariantCulture, $"http://{Loopback}:{port}/");

    /// <summary>
    /// Starts <paramref name="binary"/> and listens on <paramref name="port"/> for it, once no other host of this process
    /// listens; null when the program does not start or the port does not bind, why in <paramref name="error"/>.
    /// </summary>
    public static WebHost? Start(string binary, int port, out string error)
    {
        Bound.Wait();
        var listener = new HttpListener();
        listener.Prefixes.Add(Address(port));
        var program = Started(binary, listener, out error);
        if (program is null)
        {
            listener.Close();
            Bound.Release();
            return null;
        }

        return new WebHost(program, listener);
    }

    /// <summary>
    /// <paramref name="binary"/> started once <paramref name="listener"/> listens; null when the port does not bind or
    /// the program does not start, why in <paramref name="error"/>, and the caller lets go of what it holds.
    /// </summary>
    private static Process? Started(string binary, HttpListener listener, out string error)
    {
        try
        {
            listener.Start();
        }
        catch (HttpListenerException refused)
        {
            error = $"could not listen on {listener.Prefixes.First()}: {refused.Message}";
            return null;
        }

        var start = new ProcessStartInfo(binary) { UseShellExecute = false, RedirectStandardInput = true, RedirectStandardOutput = true };
        try
        {
            if (Process.Start(start) is { } program)
            {
                error = string.Empty;
                return program;
            }
        }
        catch (System.ComponentModel.Win32Exception refused)
        {
            error = $"could not start {binary}: {refused.Message}";
            return null;
        }

        error = $"could not start {binary}";
        return null;
    }

    /// <summary>Answers every request, one after the other, until the listener closes or the program ends.</summary>
    public void Serve()
    {
        while (_listener.IsListening && !_program.HasExited)
        {
            HttpListenerContext context;
            try
            {
                context = _listener.GetContext();
            }
            catch (HttpListenerException)
            {
                return;
            }
            catch (ObjectDisposedException)
            {
                return;
            }
            catch (InvalidOperationException)
            {
                return;
            }

            Answer(context);
        }
    }

    /// <summary>Stops listening, so <see cref="Serve"/> returns once the request in flight is answered.</summary>
    public void Stop() => _listener.Stop();

    /// <summary>
    /// Closes the program's standard input, which tells its transport no request comes any more, so its web actors stop
    /// and main returns; answers its exit status once it ends.
    /// </summary>
    public int Close()
    {
        _listener.Close();
        _program.StandardInput.Close();
        _program.WaitForExit();
        return _program.ExitCode;
    }

    /// <summary>
    /// The processor time the program spends across <paramref name="pause"/>, while no request comes: next to none when
    /// its event loop sleeps in the kernel, and all of it when the loop spins.
    /// </summary>
    public TimeSpan Idle(TimeSpan pause)
    {
        _program.Refresh();
        var before = _program.TotalProcessorTime;
        Thread.Sleep(pause);
        _program.Refresh();
        return _program.TotalProcessorTime - before;
    }

    public void Dispose()
    {
        _listener.Close();
        if (!_program.HasExited)
        {
            _program.Kill();
            _program.WaitForExit();
        }

        _program.Dispose();
        Bound.Release();
    }

    /// <summary>Answers one request: the host's own answer for what the records cannot carry, else the program's.</summary>
    private void Answer(HttpListenerContext context)
    {
        var response = context.Response;
        if (context.Request.HttpMethod != HttpMethod.Get.Method)
        {
            Write(response, (int)HttpStatusCode.NotImplemented, string.Empty);
            return;
        }

        var path = Encoding.UTF8.GetBytes(context.Request.Url?.AbsolutePath ?? string.Empty);
        if (path.Length > TextBytes)
        {
            Write(response, (int)HttpStatusCode.RequestUriTooLong, string.Empty);
            return;
        }

        if (Exchanged(path) is not { } program)
        {
            Write(response, (int)HttpStatusCode.BadGateway, string.Empty);
            return;
        }

        Write(response, program.Status, program.Body);
    }

    /// <summary>Hands the program the request for <paramref name="path"/> and reads its response; null when it ended first.</summary>
    private (int Status, string Body)? Exchanged(byte[] path)
    {
        var request = new byte[RequestBytes];
        request[0] = Get;
        request[1] = (byte)path.Length;
        path.CopyTo(request, 2);
        try
        {
            _program.StandardInput.BaseStream.Write(request);
            _program.StandardInput.BaseStream.Flush();
        }
        catch (IOException)
        {
            return null;
        }

        var answer = new byte[ResponseBytes];
        var read = 0;
        while (read < answer.Length)
        {
            var count = _program.StandardOutput.BaseStream.Read(answer, read, answer.Length - read);
            if (count == 0)
            {
                return null;
            }

            read += count;
        }

        var status = answer[0] + (answer[1] << 8);
        var length = Math.Min((int)answer[2], TextBytes);
        return (status, Encoding.UTF8.GetString(answer, 3, length));
    }

    private static void Write(HttpListenerResponse response, int status, string body)
    {
        var bytes = Encoding.UTF8.GetBytes(body);
        response.StatusCode = status;
        response.ContentType = "text/plain; charset=utf-8";
        response.ContentLength64 = bytes.Length;
        response.OutputStream.Write(bytes);
        response.Close();
    }
}
