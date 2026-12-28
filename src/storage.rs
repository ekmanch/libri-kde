//! Where Libri keeps its files on this computer, and how it writes them.
//!
//! The library lives under the XDG data home (`~/.local/share/libri/`)
//! and the display preferences under the config home (`~/.config/libri/`),
//! where the desktop's conventions put them, and what can be fetched again
//! under the cache home. Every file is written whole
//! to a sibling `.tmp` first and then renamed into place, so a crash or a
//! full disk never leaves a half-written file (docs/DESIGN.md section 10,
//! phase 2).

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// A folder that stands in for the three homes from now on, with `data`,
/// `cache` and `config` in it: the screenshot tour's copy of the files
/// (`tour`), so nothing it does reaches the real ones.
#[cfg(debug_assertions)]
static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(debug_assertions)]
pub fn use_root(root: PathBuf) {
    let _ = ROOT.set(root);
}

/// `name` under the root that stands in for the homes, when there is one.
fn rooted(name: &str) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    return ROOT.get().map(|root| root.join(name));
    #[cfg(not(debug_assertions))]
    {
        let _ = name;
        None
    }
}

/// `$XDG_DATA_HOME/libri`, or `~/.local/share/libri`. `None` without a
/// home folder.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = rooted("data") {
        return Some(dir);
    }
    xdg_dir(
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
        &[".local", "share"],
    )
}

/// `$XDG_CACHE_HOME/libri`, or `~/.cache/libri`: what can be fetched
/// again (covers, track lists, episodes, series, the IGDB token).
pub fn cache_dir() -> Option<PathBuf> {
    if let Some(dir) = rooted("cache") {
        return Some(dir);
    }
    xdg_dir(
        std::env::var_os("XDG_CACHE_HOME"),
        std::env::var_os("HOME"),
        &[".cache"],
    )
}

/// `$XDG_CONFIG_HOME/libri`, or `~/.config/libri`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = rooted("config") {
        return Some(dir);
    }
    xdg_dir(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
        &[".config"],
    )
}

/// `$XDG_CONFIG_HOME`, or `~/.config`: the desktop's own files, such as
/// Plasma's `kdeglobals`.
pub fn config_home() -> Option<PathBuf> {
    xdg_base(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
        &[".config"],
    )
}

/// The `libri` folder under the XDG base `var` names, or under `home`
/// plus `under_home` when the variable is unset or empty, as the base
/// directory specification says.
fn xdg_dir(var: Option<OsString>, home: Option<OsString>, under_home: &[&str]) -> Option<PathBuf> {
    Some(xdg_base(var, home, under_home)?.join("libri"))
}

/// The XDG base folder `var` names, or `home` plus `under_home` when the
/// variable is unset or empty.
fn xdg_base(var: Option<OsString>, home: Option<OsString>, under_home: &[&str]) -> Option<PathBuf> {
    match var.filter(|value| !value.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => {
            let mut dir = PathBuf::from(home?);
            dir.extend(under_home);
            Some(dir)
        }
    }
}

/// Writes `text` to `path` so that a crash or a full disk never leaves a
/// half-written file: the text goes to a sibling `.tmp` file first, is
/// flushed to disk, and then replaces `path` in one rename. The parent
/// folders are created as needed.
pub fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    write_file(path, text, true)
}

/// `write_atomically`, flushed to disk before the rename only with
/// `flush`: a file that can be fetched again is not worth the wait, and
/// a crash at worst leaves the one from before.
fn write_file(path: &Path, text: &str, flush: bool) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| io::Error::other("the path has no parent folder"))?;
    fs::create_dir_all(parent)?;
    let temp = temp_path(path);
    let written = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        if flush {
            file.sync_all()?;
        }
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

/// Whether `path` is under the cache home: what can be fetched again.
fn is_cache(path: &Path) -> bool {
    cache_dir().is_some_and(|cache| path.starts_with(cache))
}

/// The files waiting to be written, in the order they were first asked
/// for. A file asked for again while it waits keeps its place and takes
/// the newer text: every write is the whole file, so only the last one
/// counts.
#[derive(Default)]
struct Queue {
    order: std::collections::VecDeque<PathBuf>,
    texts: std::collections::HashMap<PathBuf, String>,
    /// The file being written right now.
    writing: Option<PathBuf>,
}

/// Writes files on a thread of its own, in order, so the window never
/// waits for the disk (`write_later`).
#[derive(Default)]
struct Writer {
    queue: std::sync::Mutex<Queue>,
    changed: std::sync::Condvar,
    started: std::sync::Once,
}

impl Writer {
    fn queue(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write(&'static self, path: &Path, text: String) {
        self.started.call_once(|| {
            let started = std::thread::Builder::new()
                .name("libri:files".into())
                .spawn(move || self.run());
            if let Err(error) = started {
                eprintln!("libri: the thread that writes the files did not start: {error}");
            }
        });
        let mut queue = self.queue();
        if queue.texts.insert(path.to_owned(), text).is_none() {
            queue.order.push_back(path.to_owned());
        }
        drop(queue);
        self.changed.notify_all();
    }

    fn run(&self) {
        let mut queue = self.queue();
        loop {
            let Some(path) = queue.order.pop_front() else {
                queue = (self.changed.wait(queue)).unwrap_or_else(|poisoned| poisoned.into_inner());
                continue;
            };
            let text = queue.texts.remove(&path).unwrap_or_default();
            queue.writing = Some(path.clone());
            drop(queue);
            if let Err(error) = write_file(&path, &text, !is_cache(&path)) {
                eprintln!("libri: could not write {}: {error}", path.display());
            }
            queue = self.queue();
            queue.writing = None;
            self.changed.notify_all();
        }
    }

    /// Waits until `path` (every file with `None`) is neither waiting
    /// nor being written.
    fn settle(&self, path: Option<&Path>) {
        let busy = |queue: &Queue| match path {
            Some(path) => queue.texts.contains_key(path) || queue.writing.as_deref() == Some(path),
            None => !queue.order.is_empty() || queue.writing.is_some(),
        };
        let mut queue = self.queue();
        while busy(&queue) {
            queue = (self.changed.wait(queue)).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

fn writer() -> &'static Writer {
    static WRITER: std::sync::OnceLock<Writer> = std::sync::OnceLock::new();
    WRITER.get_or_init(Writer::default)
}

/// Writes `text` to `path` as `write_atomically` does, but on a thread
/// of its own and in the order asked, so the caller (the window's thread
/// for most files) never waits for the disk. A file under the cache home
/// is not flushed to disk before its rename. A failure is logged. A read
/// or a removal through this module waits for the file's write first,
/// and `settle` for all of them. The tests write at once.
pub fn write_later(path: &Path, text: String) {
    #[cfg(test)]
    let at_once = !tests::IN_BACKGROUND.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(test))]
    let at_once = false;
    if at_once {
        if let Err(error) = write_file(path, &text, !is_cache(path)) {
            eprintln!("libri: could not write {}: {error}", path.display());
        }
        return;
    }
    writer().write(path, text);
}

/// Waits until every file handed to `write_later` is written: before a
/// save is sent to GitHub, and before the app closes.
pub fn settle() {
    writer().settle(None);
}

/// `library.json.tmp` next to `library.json`.
fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(OsString::from).unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

/// The text of `path`, or `None` when there is no such file. Any other
/// trouble (no permission, not valid UTF-8) is an error.
pub fn read_if_exists(path: &Path) -> io::Result<Option<String>> {
    writer().settle(Some(path));
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// A file here that could not be read, and where it was put.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aside {
    /// "settings.json".
    pub name: String,
    pub reason: String,
    /// The name it has now; `None` when it could not be renamed and is
    /// where it was.
    pub kept_as: Option<String>,
}

/// The value in the file at `path`: `None` when there is no such file. One
/// that cannot be read is never written over: it is renamed aside with an
/// `.unreadable` suffix, and what is given says so.
pub fn read_or_aside<T>(
    path: &Path,
    decode: impl Fn(&str) -> Result<T, String>,
) -> Result<Option<T>, Aside> {
    let read = read_if_exists(path).map_err(|error| error.to_string());
    let reason = match read.and_then(|text| text.map(|text| decode(&text)).transpose()) {
        Ok(value) => return Ok(value),
        Err(reason) => reason,
    };
    let aside = aside_path(path);
    let moved = fs::rename(path, &aside);
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    match &moved {
        Ok(()) => eprintln!(
            "libri: {} could not be read ({reason}); moved to {}",
            path.display(),
            aside.display()
        ),
        Err(error) => eprintln!(
            "libri: {} could not be read ({reason}) nor moved aside: {error}",
            path.display()
        ),
    }
    Err(Aside {
        name: name(path),
        reason,
        kept_as: moved.is_ok().then(|| name(&aside)),
    })
}

/// Removes `path` if it is there; a file already gone is no error.
pub fn remove_if_exists(path: &Path) -> io::Result<()> {
    writer().settle(Some(path));
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// A local timestamp for a file name: `20261027-213005`.
pub fn file_stamp() -> String {
    crate::clock::Timestamp::now().file_stamp()
}

/// `library.json.20261027-213005.unreadable` next to `library.json`: where
/// a file that does not parse is moved, never overwritten.
pub fn aside_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(OsString::from).unwrap_or_default();
    name.push(format!(".{}.unreadable", file_stamp()));
    path.with_file_name(name)
}

/// A folder of its own under the system's temp dir, removed when dropped,
/// for the tests that write files.
#[cfg(test)]
pub struct TempDir(pub PathBuf);

#[cfg(test)]
impl TempDir {
    pub fn new(name: &str) -> TempDir {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("libri-test-{}-{name}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

#[cfg(test)]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Set by the timings alone, which measure the app as it runs: the
    /// tests' writes are otherwise done at once.
    pub(crate) static IN_BACKGROUND: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);

    #[test]
    fn files_written_later_are_there_once_settled_the_last_text_of_each() {
        let dir = TempDir::new("later");
        let writer: &'static Writer = Box::leak(Box::default());
        let (one, two) = (dir.path("one.json"), dir.path("two.json"));
        for n in 0..50 {
            writer.write(&one, format!("one {n}\n"));
            writer.write(&two, format!("two {n}\n"));
        }
        writer.settle(Some(&one));
        assert_eq!(fs::read_to_string(&one).unwrap(), "one 49\n");
        writer.settle(None);
        assert_eq!(fs::read_to_string(&two).unwrap(), "two 49\n");
        assert!(!dir.path("one.json.tmp").exists());
        // With nothing waiting it returns at once.
        writer.settle(None);
    }

    #[test]
    fn the_folders_follow_the_xdg_variables_and_fall_back_to_home() {
        let home = || Some(OsString::from("/home/c"));
        assert_eq!(
            xdg_dir(Some("/data".into()), home(), &[".local", "share"]),
            Some(PathBuf::from("/data/libri"))
        );
        assert_eq!(
            xdg_dir(None, home(), &[".local", "share"]),
            Some(PathBuf::from("/home/c/.local/share/libri"))
        );
        assert_eq!(
            xdg_dir(Some("".into()), home(), &[".config"]),
            Some(PathBuf::from("/home/c/.config/libri")),
            "an empty variable counts as unset"
        );
        assert_eq!(xdg_dir(None, None, &[".config"]), None);
    }

    #[test]
    fn an_atomic_write_creates_the_folders_replaces_the_file_and_leaves_no_temp() {
        let dir = TempDir::new("storage");
        let path = dir.path("deep/er/file.json");
        assert_eq!(read_if_exists(&path).unwrap(), None);
        write_atomically(&path, "one\n").unwrap();
        write_atomically(&path, "two\n").unwrap();
        assert_eq!(read_if_exists(&path).unwrap().as_deref(), Some("two\n"));
        assert!(!temp_path(&path).exists());
        remove_if_exists(&path).unwrap();
        remove_if_exists(&path).unwrap();
        assert_eq!(read_if_exists(&path).unwrap(), None);
    }
}
