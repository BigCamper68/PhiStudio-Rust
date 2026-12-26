use super::Book;
use anyhow::{Result, ensure};
use std::{fs, path::PathBuf, sync::mpsc};

pub(super) struct Store {
    pub loading: bool,
    pub results: mpsc::Receiver<Result<Option<Book>>>,
    writes: mpsc::Sender<Book>,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        let (writes, rx) = mpsc::channel::<Book>();
        let (tx, results) = mpsc::channel();
        std::thread::spawn(move || {
            let file = root.join("room-library.json");
            let read = || -> Result<Book> {
                ensure!(!file.is_symlink(), "Invalid room library");
                if !file.try_exists()? {
                    return Ok(Book::default());
                }
                ensure!(
                    file.metadata()?.len() <= 8 * 1024 * 1024,
                    "Invalid room library"
                );
                Ok(serde_json::from_reader(fs::File::open(&file)?)?)
            };
            let initial = read();
            let writable = initial.is_ok();
            let _ = tx.send(initial.map(Some));
            while let Ok(mut book) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    book = newer;
                }
                let write = || -> Result<Option<Book>> {
                    ensure!(writable, "Invalid room library");
                    let mut staged = tempfile::NamedTempFile::new_in(&root)?;
                    serde_json::to_writer(&mut staged, &book)?;
                    staged.as_file().sync_all()?;
                    staged.persist(&file)?;
                    Ok(None)
                };
                if tx.send(write()).is_err() {
                    break;
                }
            }
        });
        Self {
            loading: true,
            results,
            writes,
        }
    }

    pub fn write(&self, book: Book) {
        let _ = self.writes.send(book);
    }
}
