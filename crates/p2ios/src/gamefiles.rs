//! Finds the player's POSTAL 2 folder in the app's Documents and says what is missing from it.
//! The setup screen (`ios/src/main.m`) asks here too, so both always agree.

use p2game::config::BootConfig;
use std::path::{Path, PathBuf};

/// Content folders the game starts without, but not as it should be.
const CONTENT: [&str; 4] = ["Textures", "Sounds", "StaticMeshes", "Animations"];

pub struct Search {
    /// The best match: the folder with the game, or with the most of it. None: nothing found.
    pub root: Option<PathBuf>,
    /// What the game cannot start without, as paths to show (`System/Engine.u`).
    pub missing: Vec<String>,
}

fn has_dir(dir: &Path, name: &str) -> bool {
    upkg::ci::join(dir, name).is_dir()
}

/// Content folders that are not in `root` (not copied yet, usually).
pub fn missing_content(root: &Path) -> Vec<&'static str> {
    CONTENT.into_iter().filter(|n| !has_dir(root, n)).collect()
}

/// What the game cannot start without that is not in `root`. Reads the inis as the game does, so
/// it asks for the map this copy starts with.
fn missing_files(root: &Path) -> Vec<String> {
    let mut missing = Vec::new();
    let maps = has_dir(root, "Maps");
    if !has_dir(root, "System") {
        missing.push("System".to_string());
        if !maps {
            missing.push("Maps".into());
        }
        return missing;
    }
    let system = upkg::ci::join(root, "System");
    let has = |name: &str| upkg::ci::join(&system, name).is_file();
    let cfg = BootConfig::load(&system);
    if let Err(e) = &cfg {
        for (live, shipped) in [("Postal2.ini", "Default.ini"), ("User.ini", "DefUser.ini")] {
            if !has(live) && !has(shipped) {
                missing.push(format!("System/{shipped}"));
            }
        }
        if missing.is_empty() {
            missing.push(format!("System/Default.ini ({e})"));
        }
    }
    for name in ["Core.u", "Engine.u"] {
        if !has(name) {
            missing.push(format!("System/{name}"));
        }
    }
    if !maps {
        missing.push("Maps".into());
    } else if let Ok(cfg) = cfg {
        let files = p2game::pkgindex::PackageFiles::new(&cfg.system_dir, &cfg.paths);
        if files.path(&cfg.startup_map).is_none() {
            missing.push(format!("Maps/{}.{}", cfg.startup_map, cfg.map_ext));
        }
    }
    missing
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}

/// Looks in Documents, its folders, and theirs: the whole game folder may have been copied into
/// the Postal2 folder that the app makes.
pub fn search(docs: &Path) -> Search {
    let mut dirs: Vec<PathBuf> = ["Postal2", "POSTAL2Complete", "POSTAL 2", "Postal 2", "POSTAL2"].iter().map(|n| docs.join(n)).collect();
    dirs.push(docs.to_path_buf());
    let children = subfolders(docs);
    dirs.extend(children.iter().cloned());
    dirs.extend(children.iter().flat_map(|c| subfolders(c)));

    let mut best = Search { root: None, missing: vec!["System".into(), "Maps".into()] };
    let mut best_parts = 0;
    for dir in dirs {
        let parts = has_dir(&dir, "System") as u32 + has_dir(&dir, "Maps") as u32;
        if parts == 0 {
            continue;
        }
        let missing = missing_files(&dir);
        if missing.is_empty() {
            return Search { root: Some(dir), missing };
        }
        if parts > best_parts {
            best_parts = parts;
            best = Search { root: Some(dir), missing };
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Docs(PathBuf);

    impl Docs {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("p2ios_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("Postal2")).unwrap();
            Self(dir)
        }

        fn put(&self, path: &str, text: &str) {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn game(&self, at: &str) {
            self.put(&format!("{at}/system/default.ini"), "[URL]\r\nLocalMap=Startup.fuk\r\nMapExt=fuk\r\n[Core.System]\r\nPaths=../System/*.u\r\nPaths=../Maps/*.fuk\r\n");
            self.put(&format!("{at}/system/defuser.ini"), "");
            self.put(&format!("{at}/system/CORE.U"), "x");
            self.put(&format!("{at}/system/engine.u"), "x");
            self.put(&format!("{at}/MAPS/startup.FUK"), "x");
        }
    }

    impl Drop for Docs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_the_game_at_each_depth_in_any_case() {
        for at in [".", "Postal2", "my copy", "Postal2/POSTAL2Complete"] {
            let docs = Docs::new("depth");
            docs.game(at);
            let s = search(&docs.0);
            assert!(s.missing.is_empty(), "{at}: {:?}", s.missing);
            assert_eq!(s.root.unwrap().canonicalize().unwrap(), docs.0.join(at).canonicalize().unwrap());
        }
    }

    #[test]
    fn names_what_is_missing() {
        let docs = Docs::new("missing");
        assert!(search(&docs.0).root.is_none());
        docs.game("Postal2/Game");
        let game = docs.0.join("Postal2/Game");
        std::fs::remove_file(game.join("system/engine.u")).unwrap();
        std::fs::remove_file(game.join("MAPS/startup.FUK")).unwrap();
        let s = search(&docs.0);
        assert_eq!(s.missing, ["System/Engine.u", "Maps/Startup.fuk"]);
        assert_eq!(s.root.as_deref(), Some(game.as_path()));
        std::fs::remove_file(game.join("system/default.ini")).unwrap();
        std::fs::remove_file(game.join("system/defuser.ini")).unwrap();
        assert_eq!(search(&docs.0).missing, ["System/Default.ini", "System/DefUser.ini", "System/Engine.u"]);
        assert_eq!(missing_content(&game), CONTENT);
    }

    #[test]
    fn a_complete_copy_wins_over_a_partial_one() {
        let docs = Docs::new("both");
        docs.put("Postal2/System/Engine.u", "x");
        docs.put("Postal2/Maps/x.fuk", "x");
        docs.game("Other");
        assert_eq!(search(&docs.0).root, Some(docs.0.join("Other")));
    }
}
