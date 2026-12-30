//! Installed apps, as the Start menu lists them.

use crate::{words, Com};
use anyhow::Result;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
    KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    id: String,
}

impl App {
    pub fn open(&self) -> Result<()> {
        crate::open(&format!("shell:AppsFolder\\{}", self.id))
    }

    /// The Start menu also lists programs that remove other programs.
    pub fn removes_something(&self) -> bool {
        words(&self.name)
            .iter()
            .any(|w| w.starts_with("uninstall") || w == "remove")
    }
}

pub fn installed() -> Result<Vec<App>> {
    let _com = Com::start();
    let mut apps = Vec::new();
    // SAFETY: plain COM calls. The names are freed after they have been copied.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let text = |item: &IShellItem, kind: SIGDN| -> Option<String> {
            let raw = item.GetDisplayName(kind).ok()?;
            let text = raw.to_string().ok();
            CoTaskMemFree(Some(raw.0 as _));
            text
        };
        loop {
            let mut one = [None];
            let mut got = 0;
            if items.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(item) = &one[0] else { break };
            if let (Some(name), Some(id)) = (
                text(item, SIGDN_NORMALDISPLAY),
                text(item, SIGDN_PARENTRELATIVEPARSING),
            ) {
                apps.push(App { name, id });
            }
        }
    }
    Ok(apps)
}

/// The apps that fit a name best. More than one means the name is not clear.
pub fn find(apps: &[App], name: &str) -> Vec<App> {
    let wanted = words(name);
    if wanted.is_empty() {
        return Vec::new();
    }
    let joined = wanted.concat();
    let rank = |app: &App| {
        let has = words(&app.name);
        if has.concat() == joined {
            Some(0)
        } else if wanted.iter().all(|w| has.contains(w)) {
            Some(1)
        } else if wanted.iter().all(|w| has.iter().any(|h| h.starts_with(w))) {
            Some(2)
        } else {
            None
        }
    };
    let Some(best) = apps.iter().filter_map(rank).min() else {
        return Vec::new();
    };
    let mut found: Vec<App> = apps
        .iter()
        .filter(|a| rank(a) == Some(best))
        .cloned()
        .collect();
    // Asking for "Word" never means the entry that uninstalls it.
    if found.iter().any(|a| !a.removes_something()) {
        found.retain(|a| !a.removes_something());
    }
    found.dedup_by(|a, b| a.name == b.name);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(apps: &[&str], name: &str) -> Vec<String> {
        let apps: Vec<App> = apps
            .iter()
            .map(|n| App {
                name: n.to_string(),
                id: String::new(),
            })
            .collect();
        find(&apps, name).into_iter().map(|a| a.name).collect()
    }

    #[test]
    fn the_closest_name_wins() {
        let apps = [
            "Visual Studio Code",
            "Visual Studio 2026",
            "WhatsApp",
            "Uninstall VLC",
            "VLC media player",
        ];
        assert_eq!(names(&apps, "whats app"), ["WhatsApp"]);
        assert_eq!(names(&apps, "VS code").len(), 0);
        assert_eq!(names(&apps, "studio code"), ["Visual Studio Code"]);
        assert_eq!(names(&apps, "visual studio").len(), 2);
        assert_eq!(names(&apps, "vlc"), ["VLC media player"]);
    }

    #[test]
    fn windows_lists_its_apps() {
        let apps = installed().unwrap();
        assert!(apps.len() > 10, "only {} apps", apps.len());
        assert!(apps.iter().all(|a| !a.id.is_empty()));
    }
}
