// LinuxDisk.ck — `File` and `Directory` over the Floor's leaves of files and directories, which call Linux. Each
// operation passes its path and its list to the leaf of its name, and the leaf answers the operation's union: it holds
// no state of its own between calls.
//
// A test's run calls its mock instead: one disk in memory that both effects see. It starts empty, and a test sets it
// up with `LinuxDisk::mock.seedFile(path, bytes)`, `LinuxDisk::mock.seedDirectory(path)` and
// `LinuxDisk::mock.refuse(path)`, which has every operation on that path answer `NoAccess`. A path is a whole name, as
// `box/note.txt`, and its directory is the name before its last `/`; a path with no `/` lies in the run's own
// directory, which is always there and which `entries` reads as `.`. It holds at most 16 files of at most 256 bytes
// each, 16 directories and 16 refused paths. A write, a make or a seed past them finds the disk full and crashes the
// run, as a full disk crashes a program over Linux: the mock never answers for what it did not keep.

mod LinuxDisk provides File, Directory

// A file of the mock disk: its path and its bytes, each filled slot from the first a byte of it.
record DiskFile { path: String, bytes: List<byte, size: 256> }

mock {
   let mut files: List<DiskFile, 16> = [];
   let mut directories: List<String, 16> = [];
   let mut refused: List<String, 16> = [];

   fn File::read(path: String, mut into: List<byte, size: n>) -> Int or NotFound or NoAccess or FileTooLarge {
      if held(refused, path) {
         NoAccess
      } else {
         match fileAt(files, path) {
         | at: Int => match files[at] {
            | Some(file) => readInto(file.bytes, into)::<Int or NotFound or NoAccess or FileTooLarge>
            | None => NotFound
            }
         | NotFound => NotFound
         }
      }
   }

   fn File::write(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess {
      if held(refused, path) {
         NoAccess
      } else {
         if !placed(directories, path) || held(directories, path) {
            NotFound
         } else {
            mut files with written(files, path, bytes);
         }
      }
   }

   fn File::append(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess {
      if held(refused, path) {
         NoAccess
      } else {
         if !placed(directories, path) || held(directories, path) {
            NotFound
         } else {
            let mut kept: List<byte, size: 256> = [];
            match fileAt(files, path) {
            | at: Int => match files[at] {
               | Some(file) => keep(kept, file.bytes)
               | None => {}
               }
            | NotFound => {}
            }
            keep(kept, bytes);
            mut files with stored(files, DiskFile { path: path, bytes: kept });
         }
      }
   }

   fn File::size(path: String) -> Int or NotFound or NoAccess {
      if held(refused, path) {
         NoAccess
      } else {
         match fileAt(files, path) {
         | at: Int => match files[at] {
            | Some(file) => file.bytes.pos()
            | None => NotFound
            }
         | NotFound => NotFound
         }
      }
   }

   fn File::remove(path: String) -> Unit or NotFound or NoAccess {
      if held(refused, path) {
         NoAccess
      } else {
         match fileAt(files, path) {
         | at: Int => {
            files.clear(at);
         }
         | NotFound => NotFound
         }
      }
   }

   fn Directory::entries(path: String, mut into: List<String<size: m>, size: n>) -> Int or NotFound or NoAccess or TooMany or NameTooLong {
      if held(refused, path) {
         NoAccess
      } else {
         let directory: String = inside(path);
         if directory != "" && !held(directories, directory) {
            NotFound
         } else {
            let names: List<String, size: 32> = children(files, directories, directory);
            listInto(names, into)::<Int or NotFound or NoAccess or TooMany or NameTooLong>
         }
      }
   }

   fn Directory::make(path: String) -> Unit or Exists or NotFound or NoAccess {
      if held(refused, path) {
         NoAccess
      } else {
         if held(directories, path) || isFile(files, path) {
            Exists
         } else {
            if !placed(directories, path) {
               NotFound
            } else {
               room(directories.append([path]));
            }
         }
      }
   }

   fn Directory::remove(path: String) -> Unit or NotFound or NoAccess or NotEmpty {
      if held(refused, path) {
         NoAccess
      } else {
         match indexOf(directories, path) {
         | at: Int => {
            let names: List<String, size: 32> = children(files, directories, path);
            if names.pos() > 0 {
               NotEmpty
            } else {
               directories.clear(at);
            }
         }
         | NotFound => NotFound
         }
      }
   }

   fn seedFile(path: String, bytes: List<byte, size: n>) -> Unit {
      mut files with written(files, path, bytes);
   }

   fn seedDirectory(path: String) -> Unit = room(directories.append([path]))

   fn refuse(path: String) -> Unit = room(refused.append([path]))
}

// The byte `/`, which ends each directory of a path.
const separator: byte = 47;

fn File::read(path: String, mut into: List<byte, size: n>) -> Int or NotFound or NoAccess or FileTooLarge = Floor::readFile(path, into)

fn File::write(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = Floor::writeFile(path, bytes)

fn File::append(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = Floor::appendFile(path, bytes)

fn File::size(path: String) -> Int or NotFound or NoAccess = Floor::fileSize(path)

fn File::remove(path: String) -> Unit or NotFound or NoAccess = Floor::removeFile(path)

fn Directory::entries(path: String, mut into: List<String<size: m>, size: n>) -> Int or NotFound or NoAccess or TooMany or NameTooLong =
   Floor::directoryEntries(path, into)

fn Directory::make(path: String) -> Unit or Exists or NotFound or NoAccess = Floor::makeDirectory(path)

fn Directory::remove(path: String) -> Unit or NotFound or NoAccess or NotEmpty = Floor::removeDirectory(path)

// Whether `paths` holds `path`.
fn held(paths: List<String, size: 16>, path: String) -> Bool {
   let mut found: Bool = false;
   for each in paths {
      if each == path {
         mut found with true;
      }
   }
   found
}

// The slot of `paths` that holds `path`, or NotFound.
fn indexOf(paths: List<String, size: 16>, path: String) -> Int or NotFound {
   let mut at: Int = -1;
   for (each, i) in paths {
      if each == path {
         mut at with i;
      }
   }
   if at < 0 { NotFound } else { at }
}

// The slot of `files` that holds the file at `path`, or NotFound.
fn fileAt(files: List<DiskFile, size: 16>, path: String) -> Int or NotFound {
   let mut at: Int = -1;
   for (file, i) in files {
      if file.path == path {
         mut at with i;
      }
   }
   if at < 0 { NotFound } else { at }
}

// Whether a file of `files` is at `path`.
fn isFile(files: List<DiskFile, size: 16>, path: String) -> Bool {
   match fileAt(files, path) {
   | at: Int => true
   | NotFound => false
   }
}

// `files` with `file` in place of the file at its path, or, when none is there, in its first empty slot.
fn stored(files: List<DiskFile, size: 16>, file: DiskFile) -> List<DiskFile, size: 16> {
   let mut kept: List<DiskFile, size: 16> = files;
   match fileAt(kept, file.path) {
   | at: Int => mut kept[at] with file
   | NotFound => room(kept.append([file]))
   }
   kept
}

// `files` with a file at `path` that holds `bytes`, in place of the one there.
fn written(files: List<DiskFile, size: 16>, path: String, bytes: List<byte, size: n>) -> List<DiskFile, size: 16> {
   let mut kept: List<byte, size: 256> = [];
   keep(kept, bytes);
   stored(files, DiskFile { path: path, bytes: kept })
}

// The bytes of `bytes` appended to `kept`.
fn keep(mut kept: List<byte, size: 256>, bytes: List<byte, size: n>) -> Unit {
   for b in bytes {
      room(kept.append([b]));
   }
}

// Crashes the run when the mock disk had no room for what it was given to keep, as a full disk crashes a program over
// Linux.
fn room(kept: Unit or CollectionFull) -> Unit {
   match kept {
   | Unit => {}
   | CollectionFull => Floor::assert(false)
   }
}

// `bytes` read into `into`, emptied first, answering how many; FileTooLarge, `into` left as it was, when they outnumber
// its slots.
fn readInto(bytes: List<byte, size: 256>, mut into: List<byte, size: n>) -> Int or FileTooLarge {
   let count: Int = bytes.pos();
   if count > into.len() {
      FileTooLarge
   } else {
      into.clear();
      for b in bytes {
         match into.append([b]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
      count
   }
}

// The index of the last `/` of `path`, or -1 when it holds none.
fn lastSeparator(path: String) -> Int {
   let mut last: Int = -1;
   for (b, i) in path {
      if b == separator {
         mut last with i;
      }
   }
   last
}

// The directory `path` lies in: its bytes before its last `/`, or "" for the run's own directory.
fn directoryOf(path: String) -> String {
   let last: Int = lastSeparator(path);
   let mut directory: String = [];
   for (b, i) in path {
      if i < last {
         match directory.append([b]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
   }
   directory
}

// The name of `path` within its directory: its bytes after its last `/`.
fn nameOf(path: String) -> String {
   let last: Int = lastSeparator(path);
   let mut name: String = [];
   for (b, i) in path {
      if i > last {
         match name.append([b]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
   }
   name
}

// The directory `entries` reads at `path`: "" for the run's own, written `.`.
fn inside(path: String) -> String = if path == "." { "" } else { path }

// Whether the directory `path` lies in is there: the run's own, or one of `directories`.
fn placed(directories: List<String, size: 16>, path: String) -> Bool {
   let directory: String = directoryOf(path);
   directory == "" || held(directories, directory)
}

// The names of the files and directories that lie in `directory`, files first.
fn children(files: List<DiskFile, size: 16>, directories: List<String, size: 16>, directory: String) -> List<String, size: 32> {
   let mut names: List<String, size: 32> = [];
   for file in files {
      if directoryOf(file.path) == directory {
         match names.append([nameOf(file.path)]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
   }
   for each in directories {
      if directoryOf(each) == directory {
         match names.append([nameOf(each)]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
   }
   names
}

// `names` written into `into`, emptied first, one a slot, answering how many; TooMany or NameTooLong, `into` left as it
// was, when they outnumber its slots or one does not fit a slot's string.
fn listInto(names: List<String, size: 32>, mut into: List<String<size: m>, size: n>) -> Int or TooMany or NameTooLong {
   let count: Int = names.pos();
   let mut longest: Int = 0;
   for name in names {
      if name.pos() > longest {
         mut longest with name.pos();
      }
   }
   if count > into.len() {
      TooMany
   } else {
      if longest > m::<Int> {
         NameTooLong
      } else {
         into.clear();
         for name in names {
            let mut slot: String<size: m> = [];
            for b in name {
               match slot.append([b]) {
               | Unit => {}
               | CollectionFull => {}
               }
            }
            match into.append([slot]) {
            | Unit => {}
            | CollectionFull => {}
            }
         }
         count
      }
   }
}
