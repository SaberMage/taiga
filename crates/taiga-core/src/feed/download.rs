//! The download of a torrent, as v1 mode 2: the application gives the `.torrent` file to
//! qBittorrent, with the folder of the anime.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{Item, Settings};
use crate::folders;

/// What to do for one item.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The `.torrent` link or the magnet link.
    pub url: String,
    /// Where the `.torrent` file goes. `None` for a magnet link.
    pub file: Option<PathBuf>,
    /// The folder of the download. `None` when qBittorrent uses its own folder.
    pub folder: Option<PathBuf>,
    pub program: PathBuf,
}

impl Plan {
    /// The arguments of qBittorrent.
    pub fn arguments(&self) -> Vec<OsString> {
        let mut arguments = Vec::new();
        if let Some(folder) = &self.folder {
            let mut argument = OsString::from("--save-path=");
            argument.push(folder);
            arguments.push(argument);
        }
        arguments.push(match &self.file {
            Some(file) => file.into(),
            None => self.url.clone().into(),
        });
        arguments
    }
}

/// The folder of the files of the anime in the library: the folder of its first episode file.
pub fn anime_folder(roots: &[folders::Item], anime_id: i32) -> Option<PathBuf> {
    let mut found = None;
    for root in roots {
        root.visit(&mut |item| {
            if found.is_none() && item.video.as_ref().is_some_and(|v| v.anime_id == anime_id) {
                found = item.path.parent().map(Path::to_path_buf);
            }
        });
    }
    found
}

/// A file name without the characters that Windows does not permit.
fn safe_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    name.trim_end_matches(['.', ' ']).trim().to_owned()
}

// [impl->REQ-TORRENT-DOWNLOAD]
/// The plan for an item. `anime_title` is the title of the anime for a new folder, and
/// `anime_folder` is its folder in the library. `torrents` is the folder of the `.torrent` files
/// in the state folder of the application.
pub fn plan(
    settings: &Settings,
    item: &Item,
    anime_title: &str,
    anime_folder: Option<&Path>,
    torrents: &Path,
) -> Result<Plan, String> {
    if settings.application.is_empty() {
        return Err("There is no torrent application in the v1 settings.".into());
    }
    let use_magnet = item.link.is_empty() || (settings.use_magnet && !item.magnet.is_empty());
    let url = if use_magnet { &item.magnet } else { &item.link };
    if url.is_empty() {
        return Err(format!("\"{}\" has no link.", item.title));
    }
    let folder = if !settings.auto_set_folder {
        None
    } else if let Some(folder) = anime_folder.filter(|_| settings.auto_use_folder) {
        Some(folder.to_path_buf())
    } else if settings.auto_create_folder
        && !settings.download_path.is_empty()
        && !safe_name(anime_title).is_empty()
    {
        Some(Path::new(&settings.download_path).join(safe_name(anime_title)))
    } else if !settings.download_path.is_empty() {
        Some(PathBuf::from(&settings.download_path))
    } else {
        None
    };
    Ok(Plan {
        url: url.clone(),
        file: (!use_magnet).then(|| torrents.join(format!("{}.torrent", safe_name(&item.title)))),
        folder,
        program: PathBuf::from(&settings.application),
    })
}

/// A function that starts a program. The GUI replaces `launch` in tests.
pub type Launch<'a> = dyn Fn(&Path, &[OsString]) -> Result<(), String> + 'a;

/// Starts the program and does not wait for it.
pub fn launch(program: &Path, arguments: &[OsString]) -> Result<(), String> {
    std::process::Command::new(program)
        .args(arguments)
        .spawn()
        .map(drop)
        .map_err(|e| format!("Cannot start {}: {e}", program.display()))
}

// [impl->REQ-TORRENT-DOWNLOAD]
/// Runs the plan: reads the `.torrent` file with `fetch`, saves it, makes the folder, and starts
/// the program with `launch`.
pub fn run(
    plan: &Plan,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    launch: &Launch,
) -> Result<(), String> {
    if let Some(file) = &plan.file {
        let bytes = fetch(&plan.url)?;
        // A torrent file is a bencoded dictionary. A web page is not a torrent.
        if !bytes.starts_with(b"d") {
            return Err(format!("{} is not a torrent file.", plan.url));
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("Cannot make {}: {e}", dir.display()))?;
        }
        std::fs::write(file, bytes).map_err(|e| format!("Cannot save {}: {e}", file.display()))?;
    }
    if let Some(folder) = &plan.folder {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("Cannot make {}: {e}", folder.display()))?;
    }
    launch(&plan.program, &plan.arguments())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn settings() -> Settings {
        Settings {
            download_path: r"D:\Downloads".into(),
            auto_create_folder: true,
            application: r"C:\qBittorrent\qbittorrent.exe".into(),
            ..Settings::default()
        }
    }

    fn item() -> Item {
        Item {
            title: "[G] Show: A/B - 01 [1080p].mkv".into(),
            link: "https://nyaa.si/download/1.torrent".into(),
            magnet: "magnet:?xt=urn:btih:ABC".into(),
            ..Item::default()
        }
    }

    // [unit->REQ-TORRENT-DOWNLOAD]
    #[test]
    fn plans_the_folder_as_v1() {
        let torrents = Path::new("state/torrents");
        let library = Path::new(r"E:\Anime\Show");
        let p = plan(&settings(), &item(), "Show: A", Some(library), torrents).unwrap();
        assert_eq!(p.folder.as_deref(), Some(library));
        assert_eq!(p.url, "https://nyaa.si/download/1.torrent");
        assert_eq!(
            p.file,
            Some(torrents.join("[G] Show_ A_B - 01 [1080p].mkv.torrent"))
        );
        assert_eq!(
            p.arguments(),
            [
                OsString::from(r"--save-path=E:\Anime\Show"),
                torrents
                    .join("[G] Show_ A_B - 01 [1080p].mkv.torrent")
                    .into()
            ]
        );

        // No folder in the library: a new folder with the title.
        let p = plan(&settings(), &item(), "Show: A", None, torrents).unwrap();
        assert_eq!(p.folder, Some(Path::new(r"D:\Downloads").join("Show_ A")));

        let no_create = Settings {
            auto_create_folder: false,
            ..settings()
        };
        let p = plan(&no_create, &item(), "Show", None, torrents).unwrap();
        assert_eq!(p.folder, Some(PathBuf::from(r"D:\Downloads")));

        let no_set = Settings {
            auto_set_folder: false,
            ..settings()
        };
        let p = plan(&no_set, &item(), "Show", Some(library), torrents).unwrap();
        assert_eq!(p.folder, None);
        assert_eq!(p.arguments().len(), 1);
    }

    // [unit->REQ-TORRENT-DOWNLOAD]
    #[test]
    fn uses_the_magnet_link_only_when_needed() {
        let torrents = Path::new("t");
        let magnet = Settings {
            use_magnet: true,
            ..settings()
        };
        let p = plan(&magnet, &item(), "Show", None, torrents).unwrap();
        assert_eq!(
            (p.url.as_str(), p.file.is_none()),
            ("magnet:?xt=urn:btih:ABC", true)
        );

        let no_link = Item {
            link: String::new(),
            ..item()
        };
        let p = plan(&settings(), &no_link, "Show", None, torrents).unwrap();
        assert_eq!(p.arguments().last().unwrap(), "magnet:?xt=urn:btih:ABC");

        let nothing = Item {
            magnet: String::new(),
            ..no_link
        };
        assert!(plan(&settings(), &nothing, "Show", None, torrents).is_err());
        let no_app = Settings {
            application: String::new(),
            ..settings()
        };
        assert!(plan(&no_app, &item(), "Show", None, torrents).is_err());
    }

    // [unit->REQ-TORRENT-DOWNLOAD]
    #[test]
    fn runs_the_plan_with_a_fake_launcher() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("Show");
        let p = plan(
            &settings(),
            &item(),
            "Show",
            Some(&library),
            &dir.path().join("torrents"),
        )
        .unwrap();
        let launched = RefCell::new(Vec::new());
        let launch = |program: &Path, arguments: &[OsString]| {
            launched
                .borrow_mut()
                .push((program.to_owned(), arguments.to_vec()));
            Ok(())
        };
        let fetch = |_: &str| Ok(b"d8:announce0:e".to_vec());
        run(&p, &fetch, &launch).unwrap();
        assert_eq!(
            std::fs::read(p.file.as_ref().unwrap()).unwrap(),
            b"d8:announce0:e"
        );
        assert!(library.is_dir());
        assert_eq!(launched.borrow().len(), 1);
        assert_eq!(launched.borrow()[0].1, p.arguments());

        // A web page instead of a torrent: no launch.
        let page = |_: &str| Ok(b"<html>".to_vec());
        assert!(run(&p, &page, &launch).is_err());
        assert_eq!(launched.borrow().len(), 1);
    }

    #[test]
    fn finds_the_folder_of_the_anime() {
        let video = |anime_id| {
            Some(crate::recognition::Match {
                anime_id,
                ..Default::default()
            })
        };
        let file = |path: &str, anime_id| folders::Item {
            path: path.into(),
            video: video(anime_id),
            ..Default::default()
        };
        let root = folders::Item {
            path: "A".into(),
            children: Some(vec![file("A/X/1.mkv", 1), file("A/Y/1.mkv", 2)]),
            ..Default::default()
        };
        assert_eq!(
            anime_folder(std::slice::from_ref(&root), 2),
            Some(PathBuf::from("A/Y"))
        );
        assert_eq!(anime_folder(&[root], 3), None);
    }
}
