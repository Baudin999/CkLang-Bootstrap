//! `settle` end to end on a real project in a temp dir: the file-level facts
//! the capability matrix cannot observe, because a cell sees an exit code and
//! never the `project.ck` the build left behind.

use std::path::{Path, PathBuf};

use super::*;

const MANIFEST_HEAD: &str = "mod Project\n\nconst name: String = \"init_settle\";\n\
    const deps: List<String> = [];\n\n";

const RECORD: &str = "record Sizes {\n  myfile: Size,\n}\n\n";

fn fenced(config: &str, value: u32) -> String {
    format!(
        "{MANIFEST_HEAD}{config}{RECORD}{MARKER}\n\nconst measured: Sizes = Sizes {{\n  \
         myfile: {value},\n}};\n"
    )
}

const NAMES_INIT: &str = "config {\n  init: Setup::measure,\n}\n\n";

const SETUP_RAISES: &str = "mod Setup\n\ndata Refusal composes Error {\n  Nothing,\n}\n\n\
    fn refuse(n: Int) -> Int effect Panic {\n  match n > 0 {\n    \
    true  -> Panic::raise(Refusal::Nothing, \"nothing to measure\")\n    false -> n\n  }\n}\n\n\
    fn measure() -> Project::Sizes {\n  let n: Int = refuse(1);\n  \
    Project::Sizes { myfile: (n)::Size }\n}\n";

const SETUP_ANSWERS: &str =
    "mod Setup\n\nfn measure() -> Project::Sizes = Project::Sizes { myfile: 68::Size }\n";

const MAIN: &str = "mod Main\n\nfn main() -> Int = (Project::measured.myfile)::Int\n";

/// A project directory under the system temp dir, removed on drop.
struct TempProject(PathBuf);

impl TempProject {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ck-init-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the project dir");
        let dir = std::fs::canonicalize(&dir).expect("canonical project dir");
        Self(dir)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).expect("write a page");
    }

    fn manifest(&self) -> String {
        std::fs::read_to_string(self.0.join("project.ck")).expect("read project.ck")
    }

    fn mtime(&self) -> std::time::SystemTime {
        std::fs::metadata(self.0.join("project.ck"))
            .and_then(|m| m.modified())
            .expect("project.ck mtime")
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stdlib() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../tests/corpus/stdlib");
    std::fs::canonicalize(root).expect("the repo stdlib")
}

/// One project, four builds, in the order a person would meet them. One test
/// rather than four so the stdlib artifact is built once for all of them.
#[test]
fn settle_writes_only_what_init_answers_and_only_when_it_ran() {
    let project = TempProject::new("settle");
    let stdlib = stdlib();
    let opt = BackendOpt::default();
    project.write("Main.ck", MAIN);
    project.write("Setup.ck", SETUP_ANSWERS);

    // Not named: nothing runs, nothing is written.
    project.write("project.ck", &fenced("", 7));
    let before = project.manifest();
    let settled = settle(&project.0, &stdlib, opt).expect("no init is no error");
    assert!(matches!(settled, Settled::NotNamed), "{settled:?}");
    assert_eq!(project.manifest(), before, "no `init` key, no write");

    // Named, and it raises: the build fails with its message, fence untouched.
    project.write("project.ck", &fenced(NAMES_INIT, 7));
    project.write("Setup.ck", SETUP_RAISES);
    let before = project.manifest();
    match settle(&project.0, &stdlib, opt) {
        Err(InitError::Failed { code, stderr, .. }) => {
            assert_eq!(code, 101, "a raise exits 101");
            assert!(stderr.contains("nothing to measure"), "{stderr}");
        }
        other => panic!("a raising init must fail the build, got {other:?}"),
    }
    assert_eq!(project.manifest(), before, "a failed init leaves the fence");

    // Named, and it answers: the fence holds the answer.
    project.write("Setup.ck", SETUP_ANSWERS);
    let settled = settle(&project.0, &stdlib, opt).expect("init answers");
    assert!(
        matches!(settled, Settled::Ran { wrote: true, .. }),
        "{settled:?}"
    );
    assert_eq!(project.manifest(), fenced(NAMES_INIT, 68));

    // Again, unchanged: byte-identical, and not even rewritten.
    let mtime = project.mtime();
    let settled = settle(&project.0, &stdlib, opt).expect("init answers again");
    assert!(
        matches!(settled, Settled::Ran { wrote: false, .. }),
        "{settled:?}"
    );
    assert_eq!(project.manifest(), fenced(NAMES_INIT, 68));
    assert_eq!(
        project.mtime(),
        mtime,
        "an unchanged answer does not touch the file"
    );
}

/// The record's fields are read off `project.ck`, and a type the bootstrap
/// cannot carry across the process boundary is refused by name.
#[test]
fn a_fence_field_of_another_type_is_refused_by_name() {
    let fs: ck_load::MemFs = [
        (
            "/app/project.ck",
            format!(
                "{MANIFEST_HEAD}{NAMES_INIT}record Sizes {{\n  myfile: Size,\n  \
                 label: String<8>,\n}}\n"
            ),
        ),
        ("/app/Setup.ck", SETUP_ANSWERS.to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = ck_load::load_project(&fs, Path::new("/app"), None);
    let (page, decl) =
        init_page(&loaded, Path::new("/app"), "Setup", "measure").expect("the init page");
    match answered_record(&loaded, page, decl) {
        Err(InitError::Refused(message)) => {
            assert!(message.contains("label: String<8>"), "{message}");
            assert!(message.contains("line 12"), "{message}");
        }
        other => panic!("a `String<8>` field must be refused, got {other:?}"),
    }
}
