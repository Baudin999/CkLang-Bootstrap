// LinuxDisk.ck — `File` over the Floor's leaves of files, which call Linux. Each operation passes its path and its
// list to the leaf of its name, and the leaf answers the operation's union: it holds no state of its own between calls.

mod LinuxDisk provides File

fn read(path: String, mut into: List<byte, size: n>) -> Int or NotFound or NoAccess or FileTooLarge = Floor::readFile(path, into)

fn write(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = Floor::writeFile(path, bytes)

fn append(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = Floor::appendFile(path, bytes)

fn size(path: String) -> Int or NotFound or NoAccess = Floor::fileSize(path)

fn remove(path: String) -> Unit or NotFound or NoAccess = Floor::removeFile(path)
