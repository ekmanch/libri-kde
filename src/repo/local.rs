//! The library in a file on this computer: `library.json` under
//! `storage::data_dir()`, written in the canonical form after every
//! change that alters it, so changes survive a restart (phase 2).

use std::io;
use std::path::{Path, PathBuf};

use crate::model::{Library, codec};
use crate::storage::{self, Aside};

use super::{LibraryRepository, Operation, RepoError};

#[derive(Debug)]
pub struct LocalLibraryRepository {
    path: PathBuf,
    library: Library,
    /// The text last read or written, to skip a write that changes
    /// nothing. `None` while the file does not hold the library in memory
    /// (a write failed), so the next change writes it whole.
    written: Option<String>,
    /// Whether `written` is the canonical form of the library in memory
    /// (it was encoded here, not read from a file someone else wrote).
    canonical: bool,
    /// The blob sha of the canonical form, once asked for; forgotten
    /// with every change.
    sha: std::cell::OnceCell<String>,
    revision: u64,
    seeded: bool,
    aside: Option<Aside>,
}

/// Why the library at a path could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// The file or its folder could not be read or written.
    Io(io::Error),
    /// The seed for a new library does not decode.
    Seed(serde_json::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Io(error) => write!(f, "{error}"),
            OpenError::Seed(error) => write!(f, "the seed library does not decode: {error}"),
        }
    }
}

impl From<io::Error> for OpenError {
    fn from(error: io::Error) -> Self {
        OpenError::Io(error)
    }
}

impl LocalLibraryRepository {
    /// Opens the library at `path`. With no file yet it starts from `seed`
    /// (the bundled fixture until phase 3 fetches GitHub's copy) and
    /// writes it. A file that cannot be read is never overwritten: it is
    /// renamed aside with an `.unreadable` suffix and the library starts
    /// from `seed` again.
    pub fn open(path: PathBuf, seed: &str) -> Result<Self, OpenError> {
        let read = storage::read_or_aside(&path, |text| {
            let library = codec::decode(text).map_err(|error| error.to_string())?;
            Ok((library, text.to_owned()))
        });
        let aside = match read {
            Ok(Some((library, text))) => {
                return Ok(LocalLibraryRepository {
                    path,
                    library,
                    written: Some(text),
                    canonical: false,
                    sha: std::cell::OnceCell::new(),
                    revision: super::next_revision(),
                    seeded: false,
                    aside: None,
                });
            }
            Ok(None) => None,
            // It is still in its place: nothing may be written there.
            Err(aside) if aside.kept_as.is_none() => {
                return Err(OpenError::Io(io::Error::other(aside.reason)));
            }
            Err(aside) => Some(aside),
        };
        let library = codec::decode(seed).map_err(OpenError::Seed)?;
        // The first write is waited for: a folder that cannot be written
        // is told at once.
        let text = codec::encode(&library);
        storage::write_atomically(&path, &text)?;
        Ok(LocalLibraryRepository {
            path,
            library,
            written: Some(text),
            canonical: true,
            sha: std::cell::OnceCell::new(),
            revision: super::next_revision(),
            seeded: true,
            aside,
        })
    }

    /// Whether it started from the seed: there was no file, or one that
    /// could not be read. It is then no copy of GitHub's, whatever
    /// `sync.json` says.
    pub fn seeded(&self) -> bool {
        self.seeded
    }

    /// The file that could not be read and was put aside.
    pub fn take_aside(&mut self) -> Option<Aside> {
        self.aside.take()
    }

    /// Where the library is kept.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes the library in memory, unless the file already holds it.
    /// The write is done on the files' own thread, after the ones asked
    /// for before it (`storage::write_later`), where a failure is logged;
    /// the next change writes the file whole again.
    fn write(&mut self) {
        self.revision = super::next_revision();
        self.sha = std::cell::OnceCell::new();
        let text = codec::encode(&self.library);
        self.canonical = true;
        if self.written.as_deref() == Some(text.as_str()) {
            return;
        }
        storage::write_later(&self.path, text.clone());
        self.written = Some(text);
    }
}

impl LibraryRepository for LocalLibraryRepository {
    fn library(&self) -> &Library {
        &self.library
    }

    /// Applies the change and writes the file. The change stays in memory
    /// when the write fails; the failure is logged, and the next change
    /// writes the file whole.
    fn apply(&mut self, operation: Operation) -> Result<&Library, RepoError> {
        let mut next = self.library.clone();
        operation.apply_to(&mut next)?;
        self.library = next;
        self.write();
        Ok(&self.library)
    }

    fn delete(&mut self) -> io::Result<()> {
        self.library = Library::default();
        self.written = None;
        self.canonical = false;
        self.sha = std::cell::OnceCell::new();
        self.revision = super::next_revision();
        storage::remove_if_exists(&self.path)
    }

    fn replace(&mut self, library: Library) {
        self.library = library;
        self.write();
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn canonical_sha(&self) -> String {
        let sha = self.sha.get_or_init(|| match &self.written {
            Some(text) if self.canonical => crate::github::blob_sha(text.as_bytes()),
            _ => crate::github::blob_sha(codec::encode(&self.library).as_bytes()),
        });
        sha.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::fixtures;
    use crate::model::EntryStatus;
    use crate::storage::TempDir;

    const MUMMY: &str = "movies/the-mummy-1999";

    fn open(dir: &TempDir) -> LocalLibraryRepository {
        LocalLibraryRepository::open(dir.path("library.json"), fixtures::LIBRARY_JSON).unwrap()
    }

    #[test]
    fn the_sha_and_the_revision_follow_every_change() {
        let sha = |repo: &LocalLibraryRepository| {
            crate::github::blob_sha(codec::encode(repo.library()).as_bytes())
        };
        let dir = TempDir::new("local");
        let mut repo = open(&dir);
        let (first, revision) = (repo.canonical_sha(), repo.revision());
        assert_eq!(first, sha(&repo));
        assert_eq!(repo.canonical_sha(), first);
        repo.apply(Operation::SetStatus {
            id: MUMMY.into(),
            status: EntryStatus::Want,
        })
        .unwrap();
        assert_ne!(repo.revision(), revision);
        assert_ne!(repo.canonical_sha(), first);
        assert_eq!(repo.canonical_sha(), sha(&repo));
        let revision = repo.revision();
        repo.replace(codec::decode(fixtures::LIBRARY_JSON).unwrap());
        assert_ne!(repo.revision(), revision);
        assert_eq!(repo.canonical_sha(), first);
        // A file written by hand, not in the canonical form: the sha is
        // the canonical form's all the same.
        let loose = fixtures::LIBRARY_JSON.replacen("{", "{ ", 1);
        fs::write(dir.path("library.json"), &loose).unwrap();
        let repo = open(&dir);
        assert_eq!(repo.canonical_sha(), first);
        assert_ne!(first, crate::github::blob_sha(loose.as_bytes()));
        // Another repository never has a number this one had.
        assert_ne!(open(&dir).revision(), repo.revision());
    }

    #[test]
    fn a_new_library_starts_from_the_seed_and_is_written_as_the_seed_is() {
        let dir = TempDir::new("local");
        let repo = open(&dir);
        assert_eq!(
            repo.library(),
            &codec::decode(fixtures::LIBRARY_JSON).unwrap()
        );
        assert_eq!(
            fs::read_to_string(dir.path("library.json")).unwrap(),
            fixtures::LIBRARY_JSON,
            "the fixture is canonical, so the file is the fixture's bytes"
        );
    }

    #[test]
    fn a_change_is_written_and_read_back_on_the_next_open() {
        let dir = TempDir::new("local");
        let mut repo = open(&dir);
        repo.apply(Operation::SetStatus {
            id: MUMMY.into(),
            status: EntryStatus::Want,
        })
        .unwrap();
        repo.apply(Operation::SetRating {
            id: MUMMY.into(),
            rating: Some(7),
        })
        .unwrap();
        let text = fs::read_to_string(dir.path("library.json")).unwrap();
        assert_eq!(text, codec::encode(repo.library()), "the canonical form");
        let again = open(&dir);
        let mummy = again.library().entry(MUMMY).unwrap();
        assert_eq!((mummy.status, mummy.rating), (EntryStatus::Want, Some(7)));
        assert!(!dir.path("library.json.tmp").exists());
    }

    #[test]
    fn a_change_that_cannot_apply_writes_nothing() {
        let dir = TempDir::new("local");
        let mut repo = open(&dir);
        let before = fs::metadata(dir.path("library.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(
            repo.apply(Operation::SetRating {
                id: MUMMY.into(),
                rating: Some(11),
            }),
            Err(RepoError::InvalidRating(11))
        );
        assert_eq!(
            repo.apply(Operation::SetStatus {
                id: "movies/nope".into(),
                status: EntryStatus::Want,
            }),
            Err(RepoError::MissingEntry("movies/nope".into()))
        );
        let after = fs::metadata(dir.path("library.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn an_unreadable_file_is_moved_aside_and_the_seed_takes_its_place() {
        let dir = TempDir::new("local");
        fs::write(dir.path("library.json"), "{ not json").unwrap();
        let mut repo = open(&dir);
        assert_eq!(repo.take_aside().unwrap().name, "library.json");
        assert_eq!(repo.library().entries.len(), {
            codec::decode(fixtures::LIBRARY_JSON).unwrap().entries.len()
        });
        assert!(repo.seeded());
        let names: Vec<String> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"library.json".to_owned()));
        let aside = names
            .iter()
            .find(|n| n.starts_with("library.json.") && n.ends_with(".unreadable"))
            .expect("the unreadable file is kept aside");
        assert_eq!(fs::read_to_string(dir.path(aside)).unwrap(), "{ not json");
    }

    #[test]
    fn delete_removes_the_file_and_empties_the_library() {
        let dir = TempDir::new("local");
        let mut repo = open(&dir);
        repo.delete().unwrap();
        assert!(!dir.path("library.json").exists());
        assert_eq!(repo.library(), &Library::default());
        repo.delete().unwrap();
        // A change after the delete starts the file again, from the
        // empty library.
        let plan = crate::model::Plan {
            id: "reading-2027".into(),
            name: "Reading".into(),
            year: Some(2027),
            ..codec::decode(fixtures::LIBRARY_JSON).unwrap().plans[0].clone()
        };
        repo.apply(Operation::AddPlan(plan)).unwrap();
        let again = open(&dir);
        assert!(again.library().entries.is_empty());
        assert_eq!(again.library().plans.len(), 1);
    }
}
