// LinuxDisk.ck — `File` and `Directory` over the Floor's leaves of files and directories, which call Linux. Each
// operation passes its path and its list to the leaf of its name, and the leaf answers the operation's union: it holds
// no state of its own between calls.

mod LinuxDisk provides File, Directory

fn File::read(path: String, mut into: List<byte, size: n>) -> Int or NotFound or NoAccess or FileTooLarge = Floor::readFile(path, into)

fn File::write(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = Floor::writeFile(path, bytes)

fn File::append(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = Floor::appendFile(path, bytes)

fn File::size(path: String) -> Int or NotFound or NoAccess = Floor::fileSize(path)

fn File::remove(path: String) -> Unit or NotFound or NoAccess = Floor::removeFile(path)

fn Directory::entries(path: String, mut into: List<String<size: m>, size: n>) -> Int or NotFound or NoAccess or TooMany or NameTooLong =
   Floor::directoryEntries(path, into)

fn Directory::make(path: String) -> Unit or Exists or NotFound or NoAccess = Floor::makeDirectory(path)

fn Directory::remove(path: String) -> Unit or NotFound or NoAccess or NotEmpty = Floor::removeDirectory(path)
