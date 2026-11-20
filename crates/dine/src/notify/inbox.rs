//! The bell: each person's notices on this machine, newest first, saved
//! after every change. The app merges the bells of every machine.

use crate::fsutil::write_private;
use dine_proto::notify::{InboxItem, Notice};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The most notices kept per person.
pub const MAX_ITEMS: usize = 200;

pub struct Inbox {
    path: PathBuf,
    /// Oldest first.
    people: BTreeMap<String, Vec<InboxItem>>,
}

impl Inbox {
    pub fn open(path: &Path) -> Inbox {
        let people = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Inbox {
            path: path.into(),
            people,
        }
    }

    fn save(&self) -> std::io::Result<()> {
        write_private(&self.path, &serde_json::to_vec(&self.people)?)
    }

    /// Adds a notice unless that person has it already.
    pub fn add(&mut self, subject: &str, notice: Notice) -> std::io::Result<()> {
        let list = self.people.entry(subject.to_owned()).or_default();
        if list.iter().any(|x| x.notice.id == notice.id) {
            return Ok(());
        }
        list.push(InboxItem {
            notice,
            read: false,
        });
        if list.len() > MAX_ITEMS {
            list.drain(..list.len() - MAX_ITEMS);
        }
        self.save()
    }

    pub fn items(&self, subject: &str) -> Vec<InboxItem> {
        let mut v = self.people.get(subject).cloned().unwrap_or_default();
        v.reverse();
        v
    }

    /// Marks these read; none: all of that person's.
    pub fn read(&mut self, subject: &str, ids: &[String]) -> std::io::Result<()> {
        if let Some(list) = self.people.get_mut(subject) {
            for x in list
                .iter_mut()
                .filter(|x| ids.is_empty() || ids.contains(&x.notice.id))
            {
                x.read = true;
            }
        }
        self.save()
    }
}
