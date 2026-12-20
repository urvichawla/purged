use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rayon::prelude::*;

pub const OLD_AFTER: Duration = Duration::from_secs(90 * 86_400);

const SKIPPED: &[&str] = &["Library", "AppData", "Applications"];
const PACKAGES: &[&str] = &[
    "app",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "fcpbundle",
];
const GIT_SIGNS: &[&str] = &["index", "HEAD", "FETCH_HEAD", "logs/HEAD"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldFolder {
    pub project: String,
    pub path: PathBuf,
    pub extra: Vec<PathBuf>,
    pub touched: SystemTime,
}

#[derive(Default)]
struct Visit {
    newest: Option<SystemTime>,
    found: Vec<Found>,
}

struct Found {
    path: PathBuf,
    touched: Option<SystemTime>,
    settled: bool,
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::symlink_metadata(path).ok()?.modified().ok()
}

fn built(path: &Path) -> Option<SystemTime> {
    [
        "",
        ".package-lock.json",
        ".yarn-integrity",
        ".modules.yaml",
        ".rustc_info.json",
        "debug",
        "release",
    ]
    .iter()
    .filter_map(|name| modified(&path.join(name)))
    .max()
}

fn is_rebuildable(dir: &Path, name: &str) -> bool {
    let path = dir.join(name);
    match name {
        "node_modules" => dir.join("package.json").is_file(),
        "target" => dir.join("Cargo.toml").is_file() && path.join(".rustc_info.json").is_file(),
        _ => false,
    }
}

fn visit(dir: &Path, top: bool) -> Visit {
    let Ok(entries) = fs::read_dir(dir) else {
        return Visit::default();
    };
    let mut all = Visit::default();
    let mut folders = Vec::new();
    let (mut project, mut git) = (false, false);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name == ".git" {
            git = true;
            all.newest = all.newest.max(
                GIT_SIGNS
                    .iter()
                    .filter_map(|sign| modified(&entry.path().join(sign)))
                    .max(),
            );
        }
        if kind.is_file() {
            project |= name == "package.json" || name == "Cargo.toml";
            if name != ".DS_Store" {
                all.newest = all
                    .newest
                    .max(entry.metadata().ok().and_then(|m| m.modified().ok()));
            }
        }
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        if !kind.is_dir()
            || name.starts_with('.')
            || PACKAGES.contains(&extension)
            || (top && SKIPPED.contains(&name.as_ref()))
        {
            continue;
        }
        if is_rebuildable(dir, &name) {
            let path = entry.path();
            all.found.push(Found {
                touched: built(&path),
                path,
                settled: false,
            });
        } else if name != "node_modules" {
            folders.push(entry.path());
        }
    }
    let inner: Vec<Visit> = folders.par_iter().map(|f| visit(f, false)).collect();
    for visit in inner {
        all.newest = all.newest.max(visit.newest);
        all.found.extend(visit.found);
    }
    if top {
        return all;
    }
    for found in all.found.iter_mut().filter(|f| !f.settled) {
        if project || git {
            found.touched = found.touched.max(all.newest);
        }
        found.settled = git;
    }
    all
}

pub fn find_old(root: &Path, now: SystemTime) -> Vec<OldFolder> {
    let mut found: Vec<(PathBuf, SystemTime)> = visit(root, true)
        .found
        .into_iter()
        .filter_map(|found| {
            let touched = found.touched?;
            let old = now.duration_since(touched).ok()? >= OLD_AFTER;
            (old && found.path.parent() != Some(root)).then_some((found.path, touched))
        })
        .collect();
    found.sort_by_key(|(path, _)| (path.components().count(), path.clone()));
    let mut folders: Vec<OldFolder> = Vec::new();
    for (path, touched) in found {
        let outer = folders.iter_mut().find(|folder| {
            folder.path.file_name() == path.file_name()
                && folder.path.parent().is_some_and(|p| path.starts_with(p))
        });
        match outer {
            Some(folder) => {
                folder.touched = folder.touched.max(touched);
                folder.extra.push(path);
            }
            None => folders.push(OldFolder {
                project: path
                    .parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path,
                extra: Vec::new(),
                touched,
            }),
        }
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: PathBuf, days: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "x").unwrap();
        age(&path, days);
    }

    fn age(path: &Path, days: u64) {
        let at = SystemTime::now() - Duration::from_secs(days * 86_400);
        fs::File::open(path).unwrap().set_modified(at).unwrap();
    }

    fn node(home: &Path, project: &str, days: u64) -> PathBuf {
        let root = home.join(project);
        put(root.join("package.json"), days);
        put(root.join("node_modules/left-pad/index.js"), 1);
        age(&root.join("node_modules"), days);
        root
    }

    #[cfg(unix)]
    #[test]
    fn finds_only_projects_left_alone_for_months() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        node(home, "code/old-shop", 200);
        node(home, "code/new-shop", 5);

        let edited = node(home, "code/edited", 200);
        put(edited.join("src/index.js"), 2);
        node(home, "code/just-installed", 200);
        age(&home.join("code/just-installed/node_modules"), 1);

        let mono = home.join("code/mono");
        node(home, "code/mono/packages/a", 300);
        put(mono.join("packages/b/main.js"), 3);
        put(mono.join(".git/HEAD"), 300);

        node(home, "code/committed", 300);
        put(home.join("code/committed/.git/index"), 4);

        let rust = home.join("code/old-tool");
        put(rust.join("Cargo.toml"), 400);
        put(rust.join("target/.rustc_info.json"), 400);
        age(&rust.join("target"), 400);

        let maven = home.join("code/java");
        put(maven.join("pom.xml"), 400);
        put(maven.join("target/app.jar"), 400);
        put(home.join("code/loose/node_modules/x/index.js"), 400);
        node(home, "Library/thing", 400);
        node(home, ".hidden/thing", 400);
        node(home, "Tool.app/Contents", 400);

        let mut names: Vec<String> = find_old(home, SystemTime::now())
            .into_iter()
            .map(|f| f.project)
            .collect();
        names.sort();
        assert_eq!(names, ["old-shop", "old-tool"]);
    }

    #[cfg(unix)]
    #[test]
    fn packages_of_one_project_count_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let root = node(home, "code/mono", 200);
        node(home, "code/mono/packages/a", 150);
        node(home, "code/mono/packages/b", 300);
        node(home, "code/mono-two", 300);
        let mut found = find_old(home, SystemTime::now());
        found.sort_by_key(|f| f.project.clone());
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].path, root.join("node_modules"));
        assert_eq!(found[0].extra.len(), 2);
        let idle = found[0].touched.elapsed().unwrap().as_secs() / 86_400;
        assert_eq!(idle, 150);
        assert!(found[1].extra.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let away = node(dir.path(), "away", 300);
        fs::create_dir_all(&home).unwrap();
        std::os::unix::fs::symlink(&away, home.join("link")).unwrap();
        let project = home.join("linked");
        put(project.join("package.json"), 300);
        std::os::unix::fs::symlink(away.join("node_modules"), project.join("node_modules"))
            .unwrap();
        assert!(find_old(&home, SystemTime::now()).is_empty());
    }
}
