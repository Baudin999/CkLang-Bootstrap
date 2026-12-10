// LinuxDisk.ck — `File` and `Directory` over Linux's syscalls, the Floor's leaves of the kernel. Each operation opens
// what it works on, reads, writes or walks it, and closes it again, so it holds no state of its own between calls: a
// read reads the file's bytes into the caller's list, `entries` walks the records getdents64 writes, and a make or a
// remove is the one syscall of its name. It answers the kernel's errors by its effect's union: nothing at the path is
// `NotFound`, the kernel refusing the program `NoAccess`, a directory there already `Exists` and one with entries
// `NotEmpty`; any other error is the machine failing under the program, which crashes it.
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

fn File::read(path: String, mut into: List<byte, size: n>) -> Int or NotFound or NoAccess or FileTooLarge {
   match Floor::open(path::<KernelPath>, read_only, 0) {
   | d: Descriptor => {
      let answer: Int or NotFound or FileTooLarge = readOpen(d, into);
      closed(d);
      answer::<Int or NotFound or NoAccess or FileTooLarge>
   }
   | e: Errno => refusal("open", e)::<Int or NotFound or NoAccess or FileTooLarge>
   }
}

fn File::write(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = opened(path, bytes, to_write)

fn File::append(path: String, bytes: List<byte, size: n>) -> Unit or NotFound or NoAccess = opened(path, bytes, to_append)

// ANCHOR: size
fn File::size(path: String) -> Int or NotFound or NoAccess {
   match Floor::open(path::<KernelPath>, read_only, 0) {
   | d: Descriptor => {
      let answer: Int or NotFound = if isDirectory(d) { NotFound } else { sizeOf(d) };
      closed(d);
      answer::<Int or NotFound or NoAccess>
   }
   | e: Errno => refusal("open", e)::<Int or NotFound or NoAccess>
   }
}
// ANCHOR_END: size

fn File::remove(path: String) -> Unit or NotFound or NoAccess {
   match Floor::unlink(path::<KernelPath>) {
   | Unit => {}
   | e: Errno => refusal("unlink", e)::<Unit or NotFound or NoAccess>
   }
}

fn Directory::entries(path: String, mut into: List<String<size: m>, size: n>) -> Int or NotFound or NoAccess or TooMany or NameTooLong {
   match Floor::open(path::<KernelPath>, to_list, 0) {
   | d: Descriptor => {
      let answer: Int or TooMany or NameTooLong = listOpen(d, into);
      closed(d);
      answer::<Int or NotFound or NoAccess or TooMany or NameTooLong>
   }
   | e: Errno => refusal("open", e)::<Int or NotFound or NoAccess or TooMany or NameTooLong>
   }
}

fn Directory::make(path: String) -> Unit or Exists or NotFound or NoAccess {
   match Floor::mkdir(path::<KernelPath>, directory_mode) {
   | Unit => {}
   | e: Errno => if e.number == exists { Exists } else { refusal("mkdir", e)::<Unit or Exists or NotFound or NoAccess> }
   }
}

fn Directory::remove(path: String) -> Unit or NotFound or NoAccess or NotEmpty {
   match Floor::rmdir(path::<KernelPath>) {
   | Unit => {}
   | e: Errno => if e.number == not_empty || e.number == exists { NotEmpty } else { refusal("rmdir", e)::<Unit or NotFound or NoAccess or NotEmpty> }
   }
}

// ── Linux's numbers, which LinuxDisk passes its leaves and reads of their answers. ──

// The flags of an open: to read; to write from the start, creating the file or emptying it; to write after its bytes,
// creating it; and to read a directory's entries. Each closes the descriptor on exec.
const read_only: Int = 524288;
const to_write: Int = 524865;
const to_append: Int = 525377;
const to_list: Int = 589824;

// The permissions a file the disk creates asks for, read and write for all, and a directory, read, write and search for
// all; the process's umask takes away what it masks.
const file_mode: Int = 438;
const directory_mode: Int = 511;

// Where lseek moves from: the start of the file, and its end.
const from_start: Int = 0;
const from_end: Int = 2;

// The error numbers the disk answers by: ENOENT, ENOTDIR and EISDIR, nothing at the path; EACCES, EPERM, EROFS and
// EBUSY, the kernel refusing the program; EEXIST, something at the path already; and ENOTEMPTY, a directory with entries.
const no_entry: Int = 2;
const not_directory: Int = 20;
const is_directory: Int = 21;
const denied: Int = 13;
const not_permitted: Int = 1;
const read_only_system: Int = 30;
const busy: Int = 16;
const exists: Int = 17;
const not_empty: Int = 39;

// Where linux_dirent64, the record getdents64 writes for each entry, holds its span, a u16, and where its name starts,
// which a 0 byte ends.
const entry_span_at: Int = 16;
const entry_name_at: Int = 19;

// The bytes of the buffer a directory's entries are read into, a batch at a time: more than the most one entry takes.
const entries_bytes: Int = 1024;

// The most reads a whole file or a directory's batches take: each reads at least one byte or one entry, and a list holds
// at most 65535 slots, so a read that finds them all full, or the end, comes after at most 65536.
const read_reach: Int = 65536;

// The most entries a batch holds, each a record of at least one byte.
const batch_reach: Int = 1024;

// ── The work of each operation over Linux ──

// What a failure of `syscall` at a path answers: NotFound for nothing at the path, NoAccess for the kernel refusing the
// program; any other is the machine failing under the program, which crashes it.
fn refusal(syscall: String, e: Errno) -> NotFound or NoAccess {
   let missing: Bool = e.number == no_entry || e.number == not_directory || e.number == is_directory;
   let refused: Bool = e.number == denied || e.number == not_permitted || e.number == read_only_system || e.number == busy;
   if !missing && !refused {
      MachineFailure::crashed(syscall, e);
   }
   if missing { NotFound } else { NoAccess }
}

// ANCHOR: helpers
// `d` closed; a close the kernel fails crashes the program.
fn closed(d: Descriptor) -> Unit {
   match Floor::close(d) {
   | Unit => {}
   | e: Errno => MachineFailure::crashed("close", e)
   }
}

// Whether `d` is a directory, which a read into no free slot tells: the kernel refuses it with EISDIR.
fn isDirectory(d: Descriptor) -> Bool {
   let mut full: List<byte, size: 1> = [0];
   match Floor::read(d, full) {
   | Int => false
   | e: Errno => {
      if e.number != is_directory {
         MachineFailure::crashed("read", e);
      }
      true
   }
   }
}

// The bytes of the file `d`, which its end lies at; it moves `d` there.
fn sizeOf(d: Descriptor) -> Int {
   match Floor::lseek(d, 0, from_end) {
   | at: Int => at
   | e: Errno => {
      MachineFailure::crashed("lseek", e);
      0
   }
   }
}
// ANCHOR_END: helpers

// `d` moved back to the start of its file.
fn rewound(d: Descriptor) -> Unit {
   match Floor::lseek(d, 0, from_start) {
   | Int => {}
   | e: Errno => MachineFailure::crashed("lseek", e)
   }
}

// The file of `d` read into `into`: NotFound for a directory, FileTooLarge, `into` as it was, for more bytes than it has
// slots; else `into` emptied and zeroed, the file's bytes read into its first slots, and how many.
fn readOpen(d: Descriptor, mut into: List<byte, size: n>) -> Int or NotFound or FileTooLarge {
   if isDirectory(d) {
      NotFound
   } else {
      if sizeOf(d) > into.len() {
         FileTooLarge
      } else {
         rewound(d);
         wiped(into);
         let mut more: Bool = true;
         while<read_reach> more {
            match Floor::read(d, into) {
            | count: Int => mut more with count > 0
            | e: Errno => {
               MachineFailure::crashed("read", e);
               mut more with false;
            }
            }
         }
         into.pos()
      }
   }
}

// `into` emptied, each of its slots holding 0, so no byte it held before stays in it.
fn wiped(mut into: List<byte, size: n>) -> Unit {
   into.clear();
   for i in n {
      match into.append([0]) {
      | Unit => {}
      | CollectionFull => {}
      }
   }
   into.clear();
}

// The file at `path` opened with `flags` and `bytes` written into it, all of them: the kernel writing fewer has met a
// full disk, which crashes the program.
fn opened(path: String, bytes: List<byte, size: n>, flags: Int) -> Unit or NotFound or NoAccess {
   match Floor::open(path::<KernelPath>, flags, file_mode) {
   | d: Descriptor => {
      match Floor::write(d, bytes) {
      | count: Int => Floor::assert(count == bytes.pos())
      | e: Errno => MachineFailure::crashed("write", e)
      }
      closed(d);
   }
   | e: Errno => refusal("open", e)::<Unit or NotFound or NoAccess>
   }
}

// What a walk over a directory's entries found: how many, and the bytes of the longest name.
record Walked { entries: Int, longest: Int }

// The entries of the directory `d` written into `into`: NameTooLong for a name longer than a slot's string, TooMany for
// more entries than `into` has slots, `into` as it was; else `into` emptied, each name written into the next slot, and
// how many. The walk writes the names into a list of its own, so `into` is written only once the walk found they fit.
fn listOpen(d: Descriptor, mut into: List<String<size: m>, size: n>) -> Int or TooMany or NameTooLong {
   let mut names: List<String<size: m>, size: n> = [];
   let found: Walked = walked(d, names);
   if found.longest > m::<Int> {
      NameTooLong
   } else {
      if found.entries > names.len() {
         TooMany
      } else {
         into.clear();
         match into.append(names) {
         | Unit => {}
         | CollectionFull => {}
         }
         into.pos()
      }
   }
}

// A walk over the entries of the directory `d` from its first, `.` and `..` left out, batch after batch, until a batch
// holds none or the walk found more entries than `names` has slots. It writes each name into the next slot of `names`,
// while one is left and the name fits it.
fn walked(d: Descriptor, mut names: List<String<size: m>, size: n>) -> Walked {
   let mut batch: List<byte, size: entries_bytes> = [];
   let mut entries: Int = 0;
   let mut longest: Int = 0;
   let mut more: Bool = true;
   while<read_reach> more {
      batch.clear();
      let read: Int = batchRead(d, batch);
      let mut at: Int = 0;
      while<batch_reach> at < read && at < entries_bytes {
         let name: Int = at + entry_name_at;
         let length: Int = nameEnd(batch, name)::<Int> - name;
         if !dotted(batch, name, length) {
            mut entries with entries + 1;
            if length > longest {
               mut longest with length;
            }
            copied(batch, name, length, names);
         }
         let span: u16 = half(batch, at + entry_span_at);
         mut at with at + span::<Int>;
      }
      mut more with read > 0 && entries <= names.len();
   }
   Walked { entries: entries, longest: longest }
}

// The next entries of the directory `d` read into `batch`, and the bytes they take; a read the kernel fails crashes the
// program.
fn batchRead(d: Descriptor, mut batch: List<byte, size: n>) -> Int {
   match Floor::getdents64(d, batch) {
   | read: Int => read
   | e: Errno => {
      MachineFailure::crashed("getdents64", e);
      0
   }
   }
}

// The name of `length` bytes that starts at `name` of `batch` written into the next slot of `into`, when one is left
// and the name fits it.
fn copied(batch: List<byte, size: b>, name: Int, length: Int, mut into: List<String<size: m>, size: n>) -> Unit {
   if into.pos() < into.len() && length <= m::<Int> {
      let end: Int = name + length;
      let mut slot: String<size: m> = [];
      for (letter, i) in batch {
         if i >= name && i < end {
            match slot.append([letter]) {
            | Unit => {}
            | CollectionFull => {}
            }
         }
      }
      match into.append([slot]) {
      | Unit => {}
      | CollectionFull => {}
      }
   } else {
      // No slot is left, or the name does not fit one: it is passed over.
   }
}

// The u16 of `bytes` at `at`, its low byte first, as Linux on x86-64 lays one out.
fn half(bytes: List<byte, size: n>, at: Int) -> u16 {
   let low: u16 = match bytes[at] { | Some(b) => b::<u16> | None => 0 };
   let high: u16 = match bytes[at + 1] { | Some(b) => b::<u16> | None => 0 };
   low + high * 256
}

// Where the name that starts at `name` of `batch` ends: the index of the 0 byte after it, which the kernel always
// writes.
fn nameEnd(batch: List<byte, size: n>, name: Int) -> u16 {
   let mut end: u16 = 0;
   let mut found: Bool = false;
   for (b, i) in batch {
      if i >= name && !found && b == 0 {
         mut end with i::<u16>;
         mut found with true;
      }
   }
   end
}

// Whether the name of `length` bytes that starts at `name` of `batch` is `.` or `..`, which `entries` leaves out.
fn dotted(batch: List<byte, size: n>, name: Int, length: Int) -> Bool {
   let first: Bool = match batch[name] { | Some(b) => b == 46 | None => false };
   let second: Bool = match batch[name + 1] { | Some(b) => b == 46 | None => false };
   (length == 1 && first) || (length == 2 && first && second)
}

// ── The mock's work ──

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
