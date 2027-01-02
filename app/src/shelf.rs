//! What the user has put at Eden's disposal: folders to work in, and skills,
//! which are ready-made instructions for one kind of task.

use anyhow::{ensure, Context, Result};
use eden_hands::folder::{self, Place};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// Skills that come with Eden. Each file begins with a few lines about it.
const BUILT_IN: [(&str, &str); 12] = [
    ("proofread", include_str!("../skills/proofread.md")),
    ("email", include_str!("../skills/email.md")),
    ("rewrite", include_str!("../skills/rewrite.md")),
    ("summarise", include_str!("../skills/summarise.md")),
    ("translate", include_str!("../skills/translate.md")),
    ("explain", include_str!("../skills/explain.md")),
    ("quiz", include_str!("../skills/quiz.md")),
    ("cards", include_str!("../skills/cards.md")),
    ("compare", include_str!("../skills/compare.md")),
    ("plan", include_str!("../skills/plan.md")),
    ("meeting", include_str!("../skills/meeting.md")),
    ("error", include_str!("../skills/error.md")),
];
static FROM_EDEN: LazyLock<Vec<Skill>> =
    LazyLock::new(|| BUILT_IN.iter().map(|(id, text)| parse(id, text)).collect());
const FOLDERS: usize = 12;
/// A token is about this many letters.
const TOKEN: usize = 4;
const OWN_SKILLS: usize = 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub group: String,
    /// One line about what it does.
    pub about: String,
    /// Something to ask with it.
    pub example: String,
    /// What the language model is told.
    pub text: String,
}

/// A skill with what belongs to it.
#[derive(Clone, Debug)]
pub struct Listed {
    pub skill: Skill,
    /// Eden may use it without being told to.
    pub on: bool,
    /// Written by the user.
    pub own: bool,
}

/// A skill in the window's list, which loads the instructions when they are opened.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Card {
    id: String,
    name: String,
    group: String,
    about: String,
    example: String,
    on: bool,
    own: bool,
    /// About how many tokens it adds to every request while it is on, and how
    /// many more to one that uses it.
    adds: usize,
    brings: usize,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    folders: Vec<PathBuf>,
    /// From the time when skills were off at first.
    #[serde(skip_serializing)]
    skills_on: Option<Vec<String>>,
    skills_off: Vec<String>,
    own_skills: Vec<Skill>,
}

impl Data {
    /// The user has left these skills of their own off. Those that come with
    /// Eden were only off because nobody had looked at them yet.
    fn brought_up_to_date(mut self) -> Self {
        if let Some(on) = self.skills_on.take() {
            let own = self.own_skills.iter().map(|s| &s.id);
            self.skills_off = own.filter(|id| !on.contains(id)).cloned().collect();
        }
        self
    }
}

pub struct Shelf {
    /// `None` in tests, which keep nothing.
    file: Option<PathBuf>,
    data: Mutex<Data>,
}

impl Shelf {
    pub fn open(file: &Path) -> Result<Self> {
        let data = match std::fs::read(file) {
            Ok(text) => serde_json::from_slice::<Data>(&text)
                .with_context(|| format!("{} is damaged", file.display()))?
                .brought_up_to_date(),
            Err(_) => Data::default(),
        };
        Ok(Self {
            file: Some(file.to_owned()),
            data: Mutex::new(data),
        })
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self {
            file: None,
            data: Mutex::default(),
        }
    }

    /// Changes something, and takes it back if it cannot be saved.
    fn change<T>(&self, action: impl FnOnce(&mut Data) -> Result<T>) -> Result<T> {
        let mut data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let before = serde_json::to_vec_pretty(&*data)?;
        let saved = action(&mut data).and_then(|result| {
            if let Some(file) = &self.file {
                let new = file.with_extension("new");
                std::fs::write(&new, serde_json::to_vec_pretty(&*data)?)?;
                std::fs::rename(new, file)?;
            }
            Ok(result)
        });
        if saved.is_err() {
            *data = serde_json::from_slice(&before)?;
        }
        saved
    }

    /// The folders by the names Eden uses for them. No two are the same.
    pub fn places(&self) -> Vec<Place> {
        let data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let mut places: Vec<Place> = Vec::new();
        for path in &data.folders {
            let name = path.file_name().unwrap_or(path.as_os_str());
            let name = name.to_string_lossy().into_owned();
            let taken = |name: &str| places.iter().any(|p| p.name.eq_ignore_ascii_case(name));
            let free = (2..).map(|n| format!("{name} {n}")).find(|n| !taken(n));
            places.push(Place {
                name: match free {
                    Some(other) if taken(&name) => other,
                    _ => name,
                },
                path: path.clone(),
            });
        }
        places
    }

    /// Returns the name Eden uses for it.
    pub fn add_folder(&self, path: &Path) -> Result<String> {
        let path = folder::may_be_added(path)?;
        let own = self.file.as_deref().and_then(Path::parent);
        if let Some(own) = own.and_then(|f| f.canonicalize().ok()) {
            // Settings are in there, and what Eden may do.
            let apart = !path.starts_with(&own) && !own.starts_with(&path);
            ensure!(apart, "my own files are in there");
        }
        self.change(|data| {
            ensure!(data.folders.len() < FOLDERS, "that is enough folders");
            if !data.folders.contains(&path) {
                data.folders.push(path.clone());
            }
            Ok(())
        })?;
        let place = self.places().into_iter().find(|p| p.path == path);
        Ok(place.map(|p| p.name).unwrap_or_default())
    }

    /// The folders of tests are where no user's folder may be.
    #[cfg(test)]
    pub fn add_any_folder(&self, path: &Path) {
        let path = path.canonicalize().unwrap();
        let add = |data: &mut Data| {
            data.folders.push(path);
            Ok(())
        };
        self.change(add).unwrap();
    }

    /// Takes the folder off the list. Nothing happens to the folder itself.
    pub fn remove_folder(&self, name: &str) -> Result<()> {
        let place = self.places().into_iter().find(|p| p.name == name);
        let place = place.context("this folder is not on the list")?;
        self.change(|data| {
            data.folders.retain(|f| *f != place.path);
            Ok(())
        })
    }

    /// What `see` makes of each skill, whether it is on, and whether it is the
    /// user's own.
    fn each<T>(&self, see: impl Fn(&Skill, bool, bool) -> T) -> Vec<T> {
        let data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let own = data.own_skills.iter().map(|s| (s, true));
        own.chain(FROM_EDEN.iter().map(|s| (s, false)))
            .map(|(skill, own)| see(skill, !data.skills_off.contains(&skill.id), own))
            .collect()
    }

    pub fn skills(&self) -> Vec<Listed> {
        self.each(|skill, on, own| Listed {
            skill: skill.clone(),
            on,
            own,
        })
    }

    pub fn cards(&self) -> Vec<Card> {
        self.each(|skill, on, own| Card {
            id: skill.id.clone(),
            name: skill.name.clone(),
            group: skill.group.clone(),
            about: skill.about.clone(),
            example: skill.example.clone(),
            on,
            own,
            adds: skill.line().chars().count().div_ceil(TOKEN),
            brings: skill.text.chars().count().div_ceil(TOKEN),
        })
    }

    pub fn skill(&self, id: &str) -> Option<Skill> {
        let data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = data.own_skills.iter().chain(FROM_EDEN.iter());
        all.find(|s| s.id == id).cloned()
    }

    pub fn switch(&self, id: &str, on: bool) -> Result<()> {
        self.skill(id).context("there is no such skill")?;
        self.change(|data| {
            data.skills_off.retain(|other| other != id);
            if !on {
                data.skills_off.push(id.to_owned());
            }
            Ok(())
        })
    }

    /// Adds a skill of the user's own, or changes it if `id` is not empty.
    /// Returns its id.
    pub fn write_skill(&self, id: &str, name: &str, about: &str, text: &str) -> Result<String> {
        let tidy = |text: &str, limit: usize| -> String {
            let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            line.chars().take(limit).collect()
        };
        let (name, about) = (tidy(name, 40), tidy(about, 120));
        let text: String = text.trim().chars().take(4000).collect();
        ensure!(!name.is_empty(), "the skill needs a name");
        ensure!(!text.is_empty(), "the skill needs instructions");
        self.change(|data| {
            let same = |s: &&mut Skill| s.id == id;
            if let Some(skill) = data.own_skills.iter_mut().find(same) {
                (skill.name, skill.about, skill.text) = (name, about, text);
                return Ok(id.to_owned());
            }
            ensure!(id.is_empty(), "there is no such skill");
            ensure!(data.own_skills.len() < OWN_SKILLS, "that is enough skills");
            let used = |n: &usize| !data.own_skills.iter().any(|s| s.id == format!("own-{n}"));
            let n = (1..).find(used).unwrap_or_default();
            let id = format!("own-{n}");
            data.own_skills.push(Skill {
                id: id.clone(),
                name,
                group: "Your own".into(),
                about,
                example: String::new(),
                text,
            });
            Ok(id)
        })
    }

    pub fn remove_skill(&self, id: &str) -> Result<()> {
        self.change(|data| {
            data.own_skills.retain(|s| s.id != id);
            data.skills_off.retain(|other| other != id);
            Ok(())
        })
    }

    /// For a backup.
    pub fn own_skills(&self) -> Vec<Skill> {
        let all = self.skills().into_iter();
        all.filter(|s| s.own).map(|s| s.skill).collect()
    }

    /// Returns false if the skill is already there.
    pub fn restore_skill(&self, skill: &Skill) -> Result<bool> {
        let known = self.own_skills();
        if known
            .iter()
            .any(|s| s.name == skill.name && s.text == skill.text)
        {
            return Ok(false);
        }
        self.write_skill("", &skill.name, &skill.about, &skill.text)?;
        Ok(true)
    }
}

impl Skill {
    /// What the language model reads about it in every request.
    pub fn line(&self) -> String {
        format!("- {}: {}\n", self.name, self.about)
    }
}

fn parse(id: &str, file: &str) -> Skill {
    let file = file.replace("\r\n", "\n");
    let (head, text) = file.split_once("\n\n").unwrap_or_default();
    let line = |key: &str| {
        let mut lines = head.lines();
        lines
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(": "))
            .unwrap_or_default()
            .to_owned()
    };
    Skill {
        id: id.into(),
        name: line("name"),
        group: line("group"),
        about: line("about"),
        example: line("example"),
        text: text.trim().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_built_in_skill_is_complete() {
        for s in Shelf::in_memory().skills() {
            let s = s.skill;
            for part in [&s.name, &s.group, &s.about, &s.example, &s.text] {
                assert!(!part.is_empty(), "{}", s.id);
            }
        }
    }

    #[test]
    fn skills_can_be_written_switched_and_removed() {
        let shelf = Shelf::in_memory();
        assert!(shelf.write_skill("", " ", "", "x").is_err());
        shelf
            .write_skill("", "Haiku", "Writes one", "Write a haiku.")
            .unwrap();
        let id = shelf
            .write_skill("own-1", "Haiku", "Writes two", "Write two.")
            .unwrap();
        assert_eq!(id, "own-1");
        assert!(shelf.switch("nothing", true).is_err());
        let first = &shelf.skills()[0];
        assert!(first.on && first.own && first.skill.text == "Write two.");
        assert!(!shelf.restore_skill(&first.skill).unwrap());
        shelf.switch("own-1", false).unwrap();
        shelf.switch("quiz", false).unwrap();
        let off = |shelf: &Shelf| -> Vec<_> {
            let cards = shelf.cards().into_iter();
            cards.filter(|c| !c.on).map(|c| c.id).collect()
        };
        assert_eq!(off(&shelf), ["own-1", "quiz"]);
        assert!(!serde_json::to_string(&shelf.cards())
            .unwrap()
            .contains("Write two"));
        // A new one in its place begins as if the old one had never been there.
        shelf.remove_skill("own-1").unwrap();
        shelf.write_skill("", "Limerick", "", "Write it.").unwrap();
        assert_eq!(off(&shelf), ["quiz"]);
    }

    #[test]
    fn skills_from_before_are_kept_as_the_user_left_them() {
        let own = |id: &str| json!({ "id": id, "name": id, "group": "", "about": "", "example": "", "text": "x" });
        let old = json!({ "folders": [], "skills_on": ["own-1"], "own_skills": [own("own-1"), own("own-2")] });
        let data: Data = serde_json::from_value(old).unwrap();
        let data = data.brought_up_to_date();
        assert_eq!(data.skills_off, ["own-2"]);
        let new = serde_json::to_value(&data).unwrap();
        assert!(new.get("skills_on").is_none());
        let again = serde_json::from_value::<Data>(new).unwrap();
        assert_eq!(again.brought_up_to_date().skills_off, ["own-2"]);
    }

    #[test]
    fn folders_are_kept_and_named_apart() {
        let root = std::env::temp_dir().join(format!("eden-shelf-{}", std::process::id()));
        // The folder for temporary files is private to programs.
        let own = eden_hands::files::own_folders();
        let own: Vec<_> = own.iter().filter(|f| f.is_dir()).take(2).collect();
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("shelf.json");
        let shelf = Shelf::open(&file).unwrap();
        assert!(shelf.add_folder(&root).is_err());
        for folder in [own[0], own[1], own[0]] {
            shelf.add_folder(folder).unwrap();
        }
        let places = Shelf::open(&file).unwrap().places();
        assert_eq!(places.len(), 2);
        assert_ne!(places[0].name, places[1].name);
        shelf.remove_folder(&places[0].name).unwrap();
        assert_eq!(Shelf::open(&file).unwrap().places().len(), 1);
        assert!(own[0].is_dir());
        std::fs::remove_dir_all(root).unwrap();
    }
}
