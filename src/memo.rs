use crate::config::{atomic_write, invalid};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memo {
    pub tasks: Vec<Task>,
    pub scratch: String,
}

#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub text: String,
    pub done: bool,
    pub starred: bool,
}

impl Memo {
    pub fn add(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.tasks.push(Task {
            text: text.into(),
            ..Task::default()
        });
        true
    }

    pub fn display_order(&self) -> Vec<usize> {
        let mut ids: Vec<_> = (0..self.tasks.len()).collect();
        ids.sort_by_key(|&i| (self.tasks[i].done, !self.tasks[i].starred));
        ids
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        atomic_write(path, &serde_json::to_vec_pretty(self).map_err(invalid)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starred_order_and_atomic_round_trip() {
        let mut m = Memo::default();
        assert!(!m.add("  "));
        m.add(" first ");
        m.add("第二条");
        m.tasks[1].starred = true;
        assert_eq!(m.display_order(), [1, 0]);
        let dir = std::env::temp_dir().join(format!("pulsepad-memo-test-{}", std::process::id()));
        let path = dir.join("memos.json");
        m.save(&path).unwrap();
        m.scratch = "命令\n第二行".into();
        m.save(&path).unwrap();
        assert_eq!(
            m,
            serde_json::from_slice::<Memo>(&std::fs::read(path).unwrap()).unwrap()
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
