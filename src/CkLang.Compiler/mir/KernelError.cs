namespace CkLang.Compiler.Mir;

/// <summary>
/// A failure of the kernel that a <see cref="MirSystemCall"/> may go on from to a block of its own, by what it means; the
/// lowering into LIR spells each as the number Linux answers it by.
/// </summary>
public enum KernelError
{
    /// <summary>ENOENT: no file or directory at a path, or at a directory on it.</summary>
    NoEntry,

    /// <summary>ENOTDIR: a name on a path, or the path itself, where a directory is wanted, is no directory.</summary>
    NotDirectory,

    /// <summary>EISDIR: a directory where a file is wanted.</summary>
    IsDirectory,

    /// <summary>EACCES: the permissions of a file or a directory refuse the call.</summary>
    Denied,

    /// <summary>EPERM: the call is not permitted at all, whatever the permissions.</summary>
    NotPermitted,

    /// <summary>EROFS: the file system is mounted read-only.</summary>
    ReadOnly,

    /// <summary>EBUSY: the directory is in use, as a mount point is.</summary>
    Busy,

    /// <summary>EEXIST: something is at the path already.</summary>
    Exists,

    /// <summary>ENOTEMPTY: the directory holds entries.</summary>
    NotEmpty,
}
