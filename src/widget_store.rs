//! The desktop cards on disk: one list of all cards, and one text file for each note.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Music,
    Note,
    Picture(PictureSize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PictureSize {
    Small,
    Medium,
    Large,
}

impl PictureSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    /// Also names the card's own file.
    pub id: u32,
    pub kind: Kind,
    /// Where the user put it, in pixels of the screen. It may be off the screen for a while,
    /// when a game changes the resolution.
    pub x: i32,
    pub y: i32,
}

impl Card {
    fn write(&self) -> String {
        let Self { id, kind, x, y } = self;
        match kind {
            Kind::Music => format!("music {id} {x} {y}\n"),
            Kind::Note => format!("note {id} {x} {y}\n"),
            Kind::Picture(size) => format!("picture {id} {x} {y} {}\n", size.name()),
        }
    }

    fn read(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        let kind = words.next()?;
        let mut number = || words.next()?.parse::<i32>().ok();
        let (id, x, y) = (number()?, number()?, number()?);
        let kind = match kind {
            "music" => Kind::Music,
            "note" => Kind::Note,
            "picture" => {
                let name = words.next()?;
                Kind::Picture(PictureSize::ALL.into_iter().find(|s| s.name() == name)?)
            }
            _ => return None,
        };
        let id = id.try_into().ok()?;
        Some(Self { id, kind, x, y })
    }
}

pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn list(&self) -> PathBuf {
        self.folder.join("cards.txt")
    }

    fn note(&self, id: u32) -> PathBuf {
        self.folder.join(format!("note-{id}.txt"))
    }

    pub fn picture(&self, id: u32) -> PathBuf {
        self.folder.join(format!("picture-{id}.png"))
    }

    /// An error means the list exists but can't be read, so it must not be replaced.
    pub fn load(&self) -> io::Result<Vec<Card>> {
        let text = or_missing(fs::read(self.list()))?.unwrap_or_default();
        let mut cards: Vec<Card> = vec![];
        for card in String::from_utf8_lossy(&text)
            .lines()
            .filter_map(Card::read)
        {
            if cards.iter().all(|c| c.id != card.id) {
                cards.push(card);
            }
        }
        // A note whose line got damaged still has its text.
        for (step, id) in (0..).zip(self.ids_of_files("note-")?) {
            let is_known = cards.iter().any(|c| c.id == id);
            if !is_known && self.read_note(id).is_ok_and(|text| !text.trim().is_empty()) {
                let (x, y) = (step * 40, step * 40);
                let kind = Kind::Note;
                cards.push(Card { id, kind, x, y });
            }
        }
        Ok(cards)
    }

    pub fn save(&self, cards: &[Card]) -> io::Result<()> {
        let text: String = cards.iter().map(Card::write).collect();
        write_safely(&self.list(), text.as_bytes())
    }

    /// A number no card and no left-over file uses.
    pub fn free_id(&self, cards: &[Card]) -> io::Result<u32> {
        let files = self.ids_of_files("")?;
        let used = cards.iter().map(|c| c.id).chain(files).max();
        Ok(used.map_or(1, |id| id + 1))
    }

    fn ids_of_files(&self, prefix: &str) -> io::Result<Vec<u32>> {
        let mut ids = vec![];
        let Some(entries) = or_missing(fs::read_dir(&self.folder))? else {
            return Ok(ids);
        };
        for entry in entries {
            let name = entry?.file_name();
            let id = name
                .to_str()
                .filter(|n| n.starts_with(prefix))
                .and_then(|n| {
                    let (_, rest) = n.split_once('-')?;
                    rest.split_once('.')?.0.parse::<u32>().ok()
                });
            ids.extend(id);
        }
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }

    /// A missing file is an empty note. Any other error means there may be text we can't see.
    pub fn read_note(&self, id: u32) -> io::Result<String> {
        let bytes = or_missing(fs::read(self.note(id)))?.unwrap_or_default();
        String::from_utf8(bytes).map_err(|_| ErrorKind::InvalidData.into())
    }

    pub fn write_note(&self, id: u32, text: &str) -> io::Result<()> {
        write_safely(&self.note(id), text.as_bytes())
    }

    /// Deletes what belongs to a card that is no longer in the list.
    pub fn delete_files(&self, card: Card) -> io::Result<()> {
        let file = match card.kind {
            Kind::Music => return Ok(()),
            Kind::Note => self.note(card.id),
            Kind::Picture(_) => self.picture(card.id),
        };
        or_missing(fs::remove_file(file)).map(|_| ())
    }
}

fn or_missing<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Writes beside the old file and then swaps, so a crash leaves the old or the new version.
fn write_safely(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("new");
    let mut file = File::create(&new)?;
    file.write_all(bytes)?;
    // The swap must not reach the disk before the content.
    file.sync_all()?;
    drop(file);
    fs::rename(&new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, deleted at the end.
    struct Folder(Store);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("orbit-test-{}-cards-{name}", std::process::id());
            Self(Store::new(std::env::temp_dir().join(name)))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0.folder);
        }
    }

    fn note(id: u32, x: i32, y: i32) -> Card {
        let kind = Kind::Note;
        Card { id, kind, x, y }
    }

    #[test]
    fn cards_and_notes_read_back_the_same() {
        let folder = Folder::new("roundtrip");
        let store = &folder.0;
        assert_eq!(store.load().unwrap(), []);
        assert!(!store.folder.exists(), "no cards, no folder");
        let mut cards = vec![note(1, 20, 30), note(7, -5, 4000)];
        cards.push(Card {
            kind: Kind::Music,
            ..note(9, 1, 2)
        });
        for (id, size) in (10..).zip(PictureSize::ALL) {
            let kind = Kind::Picture(size);
            cards.push(Card {
                id,
                kind,
                x: 3,
                y: 4,
            });
        }
        store.save(&cards).unwrap();
        assert_eq!(store.load().unwrap(), cards);
        for text in [
            "",
            "line\r\nline",
            "\u{44F}\u{431}\u{44A}\u{43B}\u{43A}\u{430} \u{1F600} \u{65E5}\u{672C}",
        ] {
            store.write_note(7, text).unwrap();
            assert_eq!(store.read_note(7).unwrap(), text);
        }
    }

    #[test]
    fn damaged_lines_lose_no_other_card_and_no_text() {
        let folder = Folder::new("damaged");
        let store = &folder.0;
        store.write_note(3, "important").unwrap();
        store.write_note(4, "").unwrap();
        let text = "note 1 10 20\nnote x 1 1\nnote 2 5\n\u{0}\u{0}\nclock 9 1 1\npicture 6 1 1\npicture 7 1 1 Huge\nnote 1 99 99\nnote 5 1 2\n";
        fs::write(store.list(), text).unwrap();
        let cards = store.load().unwrap();
        assert_eq!(cards, [note(1, 10, 20), note(5, 1, 2), note(3, 0, 0)]);
    }

    #[test]
    fn a_failed_write_leaves_the_old_version() {
        let folder = Folder::new("failed");
        let store = &folder.0;
        store.write_note(1, "old").unwrap();
        // A folder in the way of the new file makes writing fail.
        let obstacle = store.note(1).with_extension("new");
        fs::create_dir(&obstacle).unwrap();
        assert!(store.write_note(1, "new").is_err());
        assert_eq!(store.read_note(1).unwrap(), "old");
        fs::remove_dir(&obstacle).unwrap();
        // What a crash in the middle of writing leaves behind.
        fs::write(&obstacle, "ne").unwrap();
        assert_eq!(store.read_note(1).unwrap(), "old");
        store.write_note(1, "new").unwrap();
        assert_eq!(store.read_note(1).unwrap(), "new");
    }

    #[test]
    fn unreadable_files_are_reported_instead_of_looking_empty() {
        let folder = Folder::new("unreadable");
        let store = &folder.0;
        fs::create_dir_all(store.list()).unwrap();
        assert!(store.load().is_err());
        fs::write(store.note(1), [0xFF, 0xFE, 0x00]).unwrap();
        assert!(store.read_note(1).is_err());
    }

    #[test]
    fn a_new_card_never_takes_over_an_old_file() {
        let folder = Folder::new("ids");
        let store = &folder.0;
        assert_eq!(store.free_id(&[]).unwrap(), 1);
        store.write_note(8, "left over").unwrap();
        assert_eq!(store.free_id(&[note(2, 0, 0)]).unwrap(), 9);
        store.delete_files(note(8, 0, 0)).unwrap();
        store.delete_files(note(8, 0, 0)).unwrap();
        assert_eq!(store.free_id(&[note(2, 0, 0)]).unwrap(), 3);
    }
}
