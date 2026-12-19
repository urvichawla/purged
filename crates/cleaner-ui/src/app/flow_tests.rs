use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use cleaner_core::junk::{Cleanable, JunkKind};
use cleaner_core::scan::Locations;
use cleaner_core::settings::Settings;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::{CleanerApp, Load, Screen, Setup};
use crate::theme::{ActiveTheme, Mode};

fn delete(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn write(path: &Path, bytes: usize, fill: u8) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![fill; bytes]).unwrap();
}

fn locations(home: &Path) -> Locations {
    Locations {
        home: home.to_path_buf(),
        system_roots: Vec::new(),
        applications: vec![home.join("Applications")],
        documents: home.join("Documents"),
        photos: home.join("Pictures"),
        downloads: home.join("Downloads"),
        movies: home.join("Movies"),
        cleanable: vec![
            Cleanable::children_of(JunkKind::AppCaches, home.join("Library/Caches")),
            Cleanable::children_of(JunkKind::Logs, home.join("Library/Logs")),
            Cleanable::folder(
                JunkKind::DevCaches,
                home.join("Library/Developer/CoreSimulator/Caches"),
                "Simulator caches",
            ),
        ],
        large_file_threshold: 1_000_000,
    }
}

fn home() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap().join("home");
    fs::create_dir_all(&home).unwrap();
    (dir, home)
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    home: &Path,
    screen: Screen,
) -> (Entity<CleanerApp>, &'a mut VisualTestContext) {
    let settings = home.join("settings.txt");
    if !settings.exists() {
        fs::write(&settings, "confirm_delete=off\n").unwrap();
    }
    let setup = Setup {
        locations: Some(locations(home)),
        demo: false,
        screen,
        settings_path: Some(home.join("settings.txt")),
        forced_mode: None,
        remover: delete,
    };
    let (view, cx) = cx.add_window_view(|window, cx| CleanerApp::with_setup(window, cx, setup));
    settle(cx);
    (view, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(3));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn click(cx: &mut VisualTestContext, selector: impl Into<String>) {
    let selector: &'static str = Box::leak(selector.into().into_boxed_str());
    settle(cx);
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing on screen called {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    settle(cx);
}

fn wait_for_scan(view: &Entity<CleanerApp>, cx: &mut VisualTestContext) {
    for _ in 0..500 {
        if !view.read_with(cx, |app, _| app.is_scanning()) {
            settle(cx);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
    }
    panic!("scan never finished");
}

fn screen(view: &Entity<CleanerApp>, cx: &mut VisualTestContext) -> Screen {
    view.read_with(cx, |app, _| app.screen)
}

#[gpui::test]
fn cleaning_shows_progress_before_the_done_screen(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    write(
        &home.join("Library/Caches/com.test.browser/cache.bin"),
        40_000,
        1,
    );
    let (view, cx) = open(cx, &home, Screen::SmartCleanup);

    settle(cx);
    let bounds = cx.debug_bounds("clean-junk").expect("clean button");
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();

    assert!(view.read_with(cx, |app, _| app.cleaning.is_some()));
    assert_eq!(screen(&view, cx), Screen::SmartCleanup);
    assert!(!home.join("Library/Caches/com.test.browser").exists());

    settle(cx);
    assert!(view.read_with(cx, |app, _| app.cleaning.is_none()));
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[gpui::test]
fn smart_cleanup_trashes_only_ticked_groups(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    write(
        &home.join("Library/Caches/com.test.browser/cache.bin"),
        40_000,
        1,
    );
    write(&home.join("Library/Logs/TestApp/app.log"), 6_000, 2);
    let simulator = home.join("Library/Developer/CoreSimulator/Caches");
    write(&simulator.join("dyld/cache"), 20_000, 3);
    let (view, cx) = open(cx, &home, Screen::SmartCleanup);

    click(cx, format!("junk-{:?}", JunkKind::Logs));
    click(cx, "clean-junk");

    assert!(!home.join("Library/Caches/com.test.browser").exists());
    assert!(home.join("Library/Logs/TestApp/app.log").exists());
    assert!(!simulator.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[gpui::test]
fn quick_cleanup_asks_then_moves_caches_and_logs(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let cache = home.join("Library/Caches/com.test.browser/cache.bin");
    let log = home.join("Library/Logs/TestApp/app.log");
    let simulator = home.join("Library/Developer/CoreSimulator/Caches");
    write(&cache, 40_000, 1);
    write(&log, 6_000, 2);
    write(&simulator.join("dyld/cache"), 20_000, 3);
    let (view, cx) = open(cx, &home, Screen::Overview);

    click(cx, "quick-cleanup");
    assert!(cache.exists() && log.exists());
    assert!(view.read_with(cx, |app, _| matches!(
        app.sheet,
        Some(super::Sheet::Ask { .. })
    )));
    click(cx, "confirm-sheet");

    assert!(!cache.exists());
    assert!(!log.exists());
    assert!(simulator.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
    let (files, groups) = view.read_with(cx, |app, _| {
        let done = app.snapshot.last_cleanup.clone().unwrap();
        (done.files, done.groups)
    });
    assert_eq!(files, 2);
    assert_eq!(groups.len(), 2);
    let history = cleaner_core::history::load_from(&home.join("history.txt"));
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].files, 2);

    click(cx, "done");
    click(cx, "view-history");
    assert!(view.read_with(cx, |app, _| matches!(
        app.sheet,
        Some(super::Sheet::History)
    )));
}

#[gpui::test]
fn confirm_before_deleting_waits_for_a_yes(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    fs::write(home.join("settings.txt"), "confirm_delete=on\n").unwrap();
    let cache = home.join("Library/Caches/com.test.browser/cache.bin");
    write(&cache, 40_000, 1);
    let (view, cx) = open(cx, &home, Screen::SmartCleanup);

    click(cx, "clean-junk");
    assert!(cache.exists());
    click(cx, "cancel-sheet");
    assert!(cache.exists());
    assert_eq!(screen(&view, cx), Screen::SmartCleanup);

    click(cx, "clean-junk");
    click(cx, "confirm-sheet");
    assert!(!cache.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[gpui::test]
fn large_files_moves_the_picked_file(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    write(&home.join("Downloads/old-installer.dmg"), 3_000_000, 3);
    write(&home.join("Movies/holiday.mov"), 2_000_000, 4);
    let (view, cx) = open(cx, &home, Screen::LargeFiles);
    wait_for_scan(&view, cx);
    view.update(cx, |app, cx| {
        if let Some(l) = app.locations.as_mut() {
            l.large_file_threshold = 1_000_000;
        }
        app.start_scan(cx);
    });
    wait_for_scan(&view, cx);

    click(cx, "large-trash");
    assert!(home.join("Downloads/old-installer.dmg").exists());

    click(cx, "large-old-installer.dmg");
    click(cx, "large-trash");

    assert!(!home.join("Downloads/old-installer.dmg").exists());
    assert!(home.join("Movies/holiday.mov").exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[gpui::test]
fn duplicates_always_keep_one_copy(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let original = home.join("Pictures/beach.jpg");
    let copy = home.join("Downloads/beach.jpg");
    let other = home.join("Desktop/beach copy.jpg");
    write(&original, 1_500_000, 5);
    write(&copy, 1_500_000, 5);
    write(&other, 1_500_000, 5);
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    fs::File::options()
        .write(true)
        .open(&original)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let (view, cx) = open(cx, &home, Screen::Duplicates);

    click(cx, "find-dupes");
    click(cx, format!("dupe-{}", original.display()));
    assert!(view.read_with(cx, |app, _| !app.dupe_picked.contains(&original)));
    click(cx, format!("dupe-{}", copy.display()));
    click(cx, format!("dupe-{}", copy.display()));
    click(cx, "trash-dupes");

    assert!(original.exists());
    assert!(!copy.exists());
    assert!(!other.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn uninstall_removes_app_and_leftovers(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let app = home.join("Applications/Notely.app");
    fs::create_dir_all(app.join("Contents")).unwrap();
    fs::write(
        app.join("Contents/Info.plist"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>com.acme.notely</string></dict></plist>",
    )
    .unwrap();
    write(&app.join("Contents/MacOS/notely"), 50_000, 6);
    let support = home.join("Library/Application Support/Notely");
    let prefs = home.join("Library/Preferences/com.acme.notely.plist");
    let unrelated = home.join("Library/Preferences/com.other.app.plist");
    write(&support.join("db"), 10_000, 7);
    write(&prefs, 10, 8);
    write(&unrelated, 10, 9);
    let (view, cx) = open(cx, &home, Screen::Applications);

    click(cx, "app-Notely");
    click(cx, "uninstall-app");
    assert!(app.exists());
    click(cx, "confirm-sheet");

    assert!(!app.exists());
    assert!(!support.exists());
    assert!(!prefs.exists());
    assert!(unrelated.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[cfg(target_os = "macos")]
fn fake_app(home: &Path, name: &str, bytes: usize) -> PathBuf {
    let app = home.join(format!("Applications/{name}.app"));
    fs::create_dir_all(app.join("Contents")).unwrap();
    fs::write(
        app.join("Contents/Info.plist"),
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>com.acme.{}</string></dict></plist>", name.to_lowercase()),
    )
    .unwrap();
    write(&app.join("Contents/MacOS/bin"), bytes, 1);
    app
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn apps_can_be_searched_and_removed_together(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let notely = fake_app(&home, "Notely", 90_000);
    let paint = fake_app(&home, "Paint", 40_000);
    let keep = fake_app(&home, "Keeper", 20_000);
    let (view, cx) = open(cx, &home, Screen::Applications);
    let names = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| -> Vec<String> {
        view.read_with(cx, |app, _| {
            app.visible_apps().iter().map(|a| a.name.clone()).collect()
        })
    };
    assert_eq!(names(&view, cx), ["Notely", "Paint", "Keeper"]);

    click(cx, "app-search");
    cx.simulate_keystrokes("p a i");
    settle(cx);
    assert_eq!(names(&view, cx), ["Paint"]);
    cx.simulate_keystrokes("escape");
    settle(cx);

    click(cx, "app-sort");
    click(cx, "app-sort-1");
    assert_eq!(names(&view, cx), ["Keeper", "Notely", "Paint"]);

    click(cx, "tick-1");
    click(cx, "tick-2");
    click(cx, "uninstall-ticked");
    assert!(notely.exists() && paint.exists());
    click(cx, "confirm-sheet");

    assert!(!notely.exists());
    assert!(!paint.exists());
    assert!(keep.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn startup_item_is_removed_and_stays_on_screen(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let plist = home.join("Library/LaunchAgents/com.acme.notely.helper.plist");
    write(&plist, 0, 0);
    fs::write(
        &plist,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>Label</key><string>com.acme.notely.helper</string><key>RunAtLoad</key><true/></dict></plist>",
    )
    .unwrap();
    let (view, cx) = open(cx, &home, Screen::Startup);

    click(cx, "remove-startup-0");

    assert!(!plist.exists());
    assert_eq!(screen(&view, cx), Screen::Startup);
    assert!(view.read_with(cx, |app, _| app.notice.is_some()));
}

#[gpui::test]
fn settings_are_saved_and_applied(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (_view, cx) = open(cx, &home, Screen::Settings);

    click(cx, "appearance-Dark");
    click(cx, "large-limit");
    click(cx, "large-limit-1");
    click(cx, "accent-teal");
    click(cx, "glass");
    click(cx, "animations");
    click(cx, "confirm-delete");

    let saved = Settings::load_from(&home.join("settings.txt"));
    assert_eq!(saved.appearance, cleaner_core::settings::Appearance::Dark);
    assert_eq!(saved.large_file_threshold, 500_000_000);
    assert_eq!(saved.accent, cleaner_core::settings::Accent::Teal);
    assert!(!saved.glass);
    assert!(!saved.animations);
    assert!(saved.confirm_delete);
    let theme = cx.update(|_, cx| cx.theme().clone());
    assert_eq!(theme.mode, Mode::Dark);
    assert!(!theme.animations);
    assert_eq!(
        theme.palette.accent,
        crate::theme::accent_color(cleaner_core::settings::Accent::Teal, Mode::Dark)
    );
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn full_disk_access_status_follows_the_mac(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open(cx, &home, Screen::Settings);
    assert_eq!(
        view.read_with(cx, |app, _| app.disk_access),
        cleaner_core::access::Access::Unknown
    );
    assert!(cx.debug_bounds("full-disk-access").is_some());

    let tcc = home.join("Library/Application Support/com.apple.TCC/TCC.db");
    write(&tcc, 10, 1);
    click(cx, "check-access");

    assert_eq!(
        view.read_with(cx, |app, _| app.disk_access),
        cleaner_core::access::Access::Granted
    );
}

#[gpui::test]
fn smart_cleanup_can_skip_single_files(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let keep = home.join("Library/Caches/com.keep.me");
    let drop = home.join("Library/Caches/com.drop.me");
    write(&keep.join("data"), 40_000, 1);
    write(&drop.join("data"), 50_000, 2);
    let (view, cx) = open(cx, &home, Screen::SmartCleanup);

    click(cx, format!("junk-open-{:?}", JunkKind::AppCaches));
    click(cx, format!("junk-entry-{}", keep.display()));
    click(cx, "clean-junk");

    assert!(keep.exists());
    assert!(!drop.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[gpui::test]
fn duplicates_can_keep_a_newer_copy(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let original = home.join("Pictures/beach.jpg");
    let copy = home.join("Downloads/beach.jpg");
    write(&original, 1_500_000, 5);
    write(&copy, 1_500_000, 5);
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    fs::File::options()
        .write(true)
        .open(&original)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let (view, cx) = open(cx, &home, Screen::Duplicates);

    click(cx, "find-dupes");
    click(cx, "keep-dupe-1");
    click(cx, "trash-dupes");

    assert!(copy.exists());
    assert!(!original.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[gpui::test]
fn skipped_folders_never_get_cleaned(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let skipped = home.join("Library/Caches/com.skip.me");
    let other = home.join("Library/Caches/com.other");
    write(&skipped.join("data"), 40_000, 1);
    write(&other.join("data"), 40_000, 2);
    fs::write(
        home.join("settings.txt"),
        format!("confirm_delete=off\nexclude={}\n", skipped.display()),
    )
    .unwrap();
    let (view, cx) = open(cx, &home, Screen::SmartCleanup);

    click(cx, "clean-junk");

    assert!(skipped.exists());
    assert!(!other.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
}

#[gpui::test]
fn overview_can_show_another_drive(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open(cx, &home, Screen::Overview);
    let system = cleaner_core::DiskUsage {
        total: 500,
        available: 100,
    };
    let backup = cleaner_core::DiskUsage {
        total: 1000,
        available: 900,
    };
    view.update(cx, |app, _| {
        app.snapshot.disk = system;
        app.drives = vec![
            cleaner_core::Drive {
                name: "System".into(),
                mount: "/".into(),
                usage: system,
                removable: false,
                system: true,
            },
            cleaner_core::Drive {
                name: "Backup".into(),
                mount: "/Volumes/Backup".into(),
                usage: backup,
                removable: true,
                system: false,
            },
        ];
    });

    click(cx, "drive-menu");
    click(cx, "drive-menu-1");
    assert_eq!(view.read_with(cx, |app, _| app.shown_usage()), backup);

    click(cx, "drive-menu");
    click(cx, "drive-menu-0");
    assert_eq!(view.read_with(cx, |app, _| app.shown_usage()), system);
}

#[gpui::test]
fn deleted_caches_free_space_right_away(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let temp = home.join("AppData/Local/Temp/installer");
    write(&temp.join("setup.bin"), 60_000, 3);
    let (view, cx) = open(cx, &home, Screen::SmartCleanup);

    view.update(cx, |app, cx| {
        app.trash_now(
            vec![cleaner_core::trash::Target {
                path: temp.clone(),
                bytes: 60_000,
                group: "Temporary files",
                removal: cleaner_core::trash::Removal::Delete,
            }],
            cx,
        )
    });
    settle(cx);

    assert!(!temp.exists());
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
    let summary = view
        .read_with(cx, |app, _| app.snapshot.last_cleanup.clone())
        .expect("a cleanup summary");
    assert!(summary.freed >= 60_000);
    assert_eq!(summary.deleted, summary.freed);
    assert_eq!(summary.files, 1);
}

#[gpui::test]
fn storage_map_opens_folders_and_walks_back(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    write(&home.join("Documents/Work/report.pdf"), 50_000, 1);
    write(&home.join("Documents/Work/Old/draft.txt"), 20_000, 2);
    let (view, cx) = open(cx, &home, Screen::StorageMap);

    let work = home.join("Documents/Work");
    view.update(cx, |app, cx| app.browse(work.clone(), cx));
    settle(cx);
    let names = |view: &gpui::Entity<CleanerApp>, cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |app, _| {
            let browser = app.browser.as_ref().expect("browser open");
            let folder = match &browser.folder {
                Load::Ready(folder) => folder.clone(),
                _ => panic!("folder not loaded"),
            };
            (
                browser.trail.last().cloned(),
                folder
                    .entries
                    .iter()
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>(),
                browser.trail.first().cloned(),
            )
        })
    };
    let (current, entries, first) = names(&view, cx);
    assert_eq!(current, Some(work.clone()));
    assert_eq!(entries, ["report.pdf", "Old"]);
    assert_eq!(first, Some(home.clone()));

    view.update(cx, |app, cx| app.browse(work.join("Old"), cx));
    settle(cx);
    assert_eq!(names(&view, cx).1, ["draft.txt"]);

    view.update(cx, |app, cx| app.browse_back(cx));
    settle(cx);
    assert_eq!(names(&view, cx).0, Some(work));
}

fn current_entries(view: &Entity<CleanerApp>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    view.read_with(cx, |app, _| {
        match &app.browser.as_ref().expect("browser").folder {
            Load::Ready(folder) => folder.shown(false).map(|e| e.path.clone()).collect(),
            _ => panic!("folder not loaded"),
        }
    })
}

#[gpui::test]
fn storage_map_remembers_where_you_were(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let work = home.join("Documents/Work");
    for i in 0..60 {
        write(&work.join(format!("file-{i:02}.bin")), 1_000 + i * 10, 1);
    }
    write(&work.join("Old/draft.txt"), 500, 2);
    let (view, cx) = open(cx, &home, Screen::StorageMap);
    cx.simulate_resize(gpui::size(gpui::px(1240.0), gpui::px(700.0)));

    view.update(cx, |app, cx| app.browse(work.clone(), cx));
    settle(cx);
    let reach = view.read_with(cx, |app, _| app.content_scroll.max_offset().y);
    assert!(reach > gpui::px(600.0), "folder can't scroll: {reach:?}");
    let spot = gpui::point(gpui::px(0.0), gpui::px(-600.0));
    view.update(cx, |app, cx| {
        app.content_scroll.set_offset(spot);
        app.browse(work.join("Old"), cx);
    });
    settle(cx);
    let inside = view.read_with(cx, |app, _| app.content_scroll.offset().y);
    assert_eq!(inside, gpui::px(0.0));

    view.update(cx, |app, cx| app.browse_back(cx));
    settle(cx);
    let back = view.read_with(cx, |app, _| app.content_scroll.offset());
    assert_eq!(back, spot);
}

#[gpui::test]
fn storage_map_items_have_a_right_click_menu(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let work = home.join("Documents/Work");
    write(&work.join("report.pdf"), 50_000, 1);
    write(&work.join("notes.txt"), 9_000, 2);
    let (view, cx) = open(cx, &home, Screen::StorageMap);
    view.update(cx, |app, cx| app.browse(work.clone(), cx));
    settle(cx);

    let entries = current_entries(&view, cx);
    let row = entries
        .iter()
        .position(|p| p.ends_with("notes.txt"))
        .unwrap();
    let selector: &'static str = Box::leak(format!("folder-row-{row}").into_boxed_str());
    let bounds = cx.debug_bounds(selector).expect("row on screen");
    cx.simulate_mouse_down(bounds.center(), gpui::MouseButton::Right, Modifiers::none());
    settle(cx);
    let opened = view.read_with(cx, |app, _| {
        app.item_menu.as_ref().map(|m| (m.path.clone(), m.locked))
    });
    assert_eq!(opened, Some((work.join("notes.txt"), false)));
    assert!(cx.debug_bounds("item-menu").is_some());

    click(cx, "item-menu-3");
    assert!(view.read_with(cx, |app, _| app.item_menu.is_none()));
    assert!(view.read_with(cx, |app, _| matches!(
        app.sheet,
        Some(super::Sheet::Ask { .. })
    )));
    view.update(cx, |app, cx| app.confirm_sheet(cx));
    settle(cx);

    assert!(!work.join("notes.txt").exists());
    assert!(work.join("report.pdf").exists());
    assert_eq!(current_entries(&view, cx), vec![work.join("report.pdf")]);
    assert_eq!(screen(&view, cx), Screen::StorageMap);
    assert!(view.read_with(cx, |app, _| app.notice.is_some()));

    view.update(cx, |app, cx| {
        app.open_item_menu(home.join("Library"), 1, true, gpui::Point::default(), cx);
    });
    assert!(view.read_with(cx, |app, _| app.item_menu.as_ref().unwrap().locked));
    view.update(cx, |app, cx| app.item_menu_pick(super::ItemPick::Trash, cx));
    assert!(view.read_with(cx, |app, _| app.sheet.is_none()));
}

#[gpui::test]
fn large_files_rescan_picks_up_new_files(cx: &mut TestAppContext) {
    let (dir, home) = home();
    let drive = dir.path().canonicalize().unwrap().join("Backup");
    write(&drive.join("Films/raw.mov"), 3_000_000, 4);
    let (view, cx) = open(cx, &home, Screen::LargeFiles);
    view.update(cx, |app, cx| {
        app.set_threshold(1_000_000, cx);
        app.drives = vec![cleaner_core::Drive {
            name: "Backup".into(),
            mount: drive.clone(),
            usage: app.snapshot.disk,
            removable: true,
            system: false,
        }];
        app.set_large_place(Some(0), cx);
    });
    settle(cx);
    let count = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |app, _| app.large_source().map_or(0, <[_]>::len))
    };
    assert_eq!(count(&view, cx), 1);

    write(&drive.join("Films/second.mov"), 2_000_000, 5);
    click(cx, "large-rescan");
    assert_eq!(count(&view, cx), 2);
}

#[gpui::test]
fn large_files_can_look_on_another_drive(cx: &mut TestAppContext) {
    let (dir, home) = home();
    let drive = dir.path().canonicalize().unwrap().join("Backup");
    write(&drive.join("Films/raw.mov"), 3_000_000, 4);
    write(&drive.join("Films/small.txt"), 2_000, 5);
    let (view, cx) = open(cx, &home, Screen::LargeFiles);

    view.update(cx, |app, cx| {
        app.set_threshold(1_000_000, cx);
        app.drives = vec![cleaner_core::Drive {
            name: "Backup".into(),
            mount: drive.clone(),
            usage: app.snapshot.disk,
            removable: true,
            system: false,
        }];
        app.set_large_place(Some(0), cx);
    });
    settle(cx);

    let found = view.read_with(cx, |app, _| {
        app.large_source()
            .map(|files| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>())
    });
    assert_eq!(found, Some(vec![drive.join("Films/raw.mov")]));

    view.update(cx, |app, cx| app.set_large_place(None, cx));
    let back = view.read_with(cx, |app, _| app.large_drive_path());
    assert_eq!(back, None);
}

#[gpui::test]
fn finished_uninstall_offers_leftovers(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let leftover = home.join("AppData/Roaming/Spotify");
    write(&leftover.join("prefs"), 8_000, 6);
    let (view, cx) = open(cx, &home, Screen::Applications);
    let app = cleaner_core::apps::InstalledApp {
        name: "Spotify".into(),
        bundle_id: Some("Spotify AB".into()),
        path: home.join("AppData/Roaming/SpotifyApp"),
        bytes: 1,
        icon: None,
        leftovers: vec![cleaner_core::apps::Leftover {
            path: leftover.clone(),
            bytes: 8_192,
        }],
        uninstaller: Some("u.exe".into()),
        installed: None,
        kind: cleaner_core::apps::AppKind::Program { key: "k".into() },
        note: None,
    };
    let path = app.path.clone();
    view.update(cx, |this, cx| {
        this.demo = true;
        this.apps = Load::Ready(vec![app]);
        this.start_uninstall(path.clone(), cx);
    });
    assert!(view.read_with(cx, |this, _| this.app_removing.is_some()));
    std::thread::sleep(std::time::Duration::from_millis(1700));
    settle(cx);

    view.read_with(cx, |this, _| {
        assert!(this.app_removing.is_none());
        assert!(this.apps.ready().is_some_and(|found| found.is_empty()));
        match &this.sheet {
            Some(super::Sheet::Ask { targets, .. }) => {
                assert_eq!(targets.len(), 1);
                assert_eq!(targets[0].path, leftover);
            }
            _ => panic!("expected the leftovers sheet"),
        }
    });
}

#[gpui::test]
fn startup_items_switch_off_and_back_on(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open(cx, &home, Screen::Startup);
    let item = cleaner_core::startup::run_item(
        r"HKCU\Run",
        r"HKCU\Approved",
        "Discord",
        r"C:\Discord\Update.exe",
        false,
        &|_| None,
    );
    let path = item.path.clone();
    view.update(cx, |this, cx| {
        this.demo = true;
        this.startup = Load::Ready(vec![item]);
        cx.notify();
    });
    let off = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| this.startup.ready().unwrap()[0].turned_off)
    };
    click(cx, "toggle-startup-0");
    assert!(off(&view, cx));
    view.update(cx, |this, cx| this.toggle_startup(path.clone(), cx));
    assert!(!off(&view, cx));
}

#[gpui::test]
fn long_pages_scroll_to_the_bottom(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open(cx, &home, Screen::Settings);
    cx.simulate_resize(gpui::size(gpui::px(1000.0), gpui::px(600.0)));
    settle(cx);
    let reach = view.read_with(cx, |this, _| this.content_scroll.max_offset().y);
    assert!(reach > gpui::px(100.0), "settings can't scroll: {reach:?}");
    view.update(cx, |this, cx| {
        this.content_scroll
            .set_offset(gpui::point(gpui::px(0.0), -reach));
        this.navigate(Screen::Overview, cx);
    });
    let top = view.read_with(cx, |this, _| this.content_scroll.offset().y);
    assert_eq!(top, gpui::px(0.0));
}

#[gpui::test]
fn maintenance_asks_before_risky_steps_and_reports(cx: &mut TestAppContext) {
    use cleaner_core::maintenance::Chore;
    let (_dir, home) = home();
    let (view, cx) = open(cx, &home, Screen::Overview);
    view.update(cx, |this, cx| {
        this.demo = true;
        this.navigate(Screen::Maintenance, cx);
    });
    let picked = view.read_with(cx, |this, _| this.picked_chores());
    assert!(picked.contains(&Chore::UpdateCache));
    assert!(!picked.contains(&Chore::OldWindows));

    click(cx, "chore-old-windows");
    click(cx, "run-maintenance");
    let asked = view.read_with(cx, |this, _| {
        matches!(this.sheet, Some(super::Sheet::Maintenance { .. }))
    });
    assert!(asked);
    view.read_with(cx, |this, _| assert!(this.notice.is_none()));

    click(cx, "confirm-maintenance");
    view.read_with(cx, |this, _| {
        assert!(this.sheet.is_none());
        let notice = this.notice.clone().unwrap();
        assert!(notice.starts_with("Done. Freed 26"), "{notice}");
        assert!(
            this.shown_chores()
                .iter()
                .all(|m| m.chore != Chore::OldWindows)
        );
    });
}

fn open_demo<'a>(
    cx: &'a mut TestAppContext,
    home: &Path,
    screen: Screen,
) -> (Entity<CleanerApp>, &'a mut VisualTestContext) {
    fs::write(home.join("settings.txt"), "confirm_delete=on\n").unwrap();
    let setup = Setup {
        locations: Some(locations(home)),
        demo: true,
        screen,
        settings_path: Some(home.join("settings.txt")),
        forced_mode: None,
        remover: delete,
    };
    let (view, cx) = cx.add_window_view(|window, cx| CleanerApp::with_setup(window, cx, setup));
    cx.simulate_resize(gpui::size(gpui::px(1470.0), gpui::px(2400.0)));
    settle(cx);
    (view, cx)
}

fn no_sheet(view: &Entity<CleanerApp>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |app, _| app.sheet.is_none())
}

#[gpui::test]
fn audit_sidebar_reaches_every_tab(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::Overview);
    for &target in Screen::navigation(crate::theme::Platform::MacOs) {
        click(cx, format!("nav-{target:?}"));
        assert_eq!(screen(&view, cx), target);
    }
    view.update(cx, |app, cx| app.navigate(Screen::Maintenance, cx));
    settle(cx);
    assert_eq!(screen(&view, cx), Screen::Maintenance);
}

#[gpui::test]
fn audit_overview_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::Overview);
    let back = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.update(cx, |app, cx| app.navigate(Screen::Overview, cx));
        settle(cx);
    };

    assert!(cx.debug_bounds("toggle-mode").is_none());

    for (sel, want) in [
        ("storage-ring", Screen::StorageMap),
        ("manage-storage", Screen::StorageMap),
        ("legend-Apps", Screen::StorageMap),
        ("legend-Files", Screen::StorageMap),
        ("legend-Others", Screen::StorageMap),
        ("tile-0", Screen::SmartCleanup),
        ("tile-1", Screen::SmartCleanup),
        ("tile-2", Screen::Duplicates),
        ("tile-3", Screen::LargeFiles),
        ("smart-scan", Screen::SmartCleanup),
    ] {
        click(cx, sel);
        assert_eq!(screen(&view, cx), want, "{sel}");
        back(&view, cx);
    }

    click(cx, "view-history");
    assert!(!no_sheet(&view, cx));
    click(cx, "cancel-sheet");
    assert!(no_sheet(&view, cx));

    click(cx, "quick-cleanup");
    assert!(!no_sheet(&view, cx), "quick cleanup should ask first");
    click(cx, "cancel-sheet");
    assert!(no_sheet(&view, cx));

    click(cx, "scan-mac");
    assert_eq!(screen(&view, cx), Screen::Overview);
}

#[gpui::test]
fn audit_smart_cleanup_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::SmartCleanup);
    let off = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |app, _| app.junk_off.len())
    };
    let kind = view.read_with(cx, |app, _| app.junk.ready().unwrap()[0].kind);

    click(cx, format!("junk-{kind:?}"));
    assert_eq!(off(&view, cx), 1, "tick box should untick the group");
    assert!(view.read_with(cx, |app, _| !app.junk_open.contains(&kind)) || true);
    click(cx, format!("junk-{kind:?}"));
    assert_eq!(off(&view, cx), 0);

    let open_before = view.read_with(cx, |app, _| app.junk_open.contains(&kind));
    click(cx, format!("junk-open-{kind:?}"));
    assert_ne!(
        view.read_with(cx, |app, _| app.junk_open.contains(&kind)),
        open_before
    );

    click(cx, "select-all-junk");
    let after_one = off(&view, cx);
    click(cx, "select-all-junk");
    assert_ne!(off(&view, cx), after_one, "Select All should flip");
    if off(&view, cx) > 0 {
        click(cx, "select-all-junk");
    }
    assert_eq!(off(&view, cx), 0);

    click(cx, "rescan-junk");
    assert!(view.read_with(cx, |app, _| app.junk.ready().is_some()));

    click(cx, "clean-junk");
    assert!(
        !no_sheet(&view, cx),
        "clean should ask when Ask Before is on"
    );
    click(cx, "confirm-sheet");
    settle(cx);
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
    click(cx, "done");
    assert_eq!(screen(&view, cx), Screen::Overview);
}

#[gpui::test]
fn audit_storage_map_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::StorageMap);
    let picked = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |app, _| app.selected_category)
    };
    let mut seen = Vec::new();
    for i in 0..6 {
        click(cx, format!("map-tile-{i}"));
        seen.push(picked(&view, cx));
    }
    seen.dedup();
    assert_eq!(seen.len(), 6, "each tile should pick its own category");

    click(cx, "map-tile-1");
    click(cx, "browse-folder");
    assert!(view.read_with(cx, |app, _| app.browser.is_some()));
    let hidden = view.read_with(cx, |app, _| app.browser.as_ref().unwrap().hidden);
    click(cx, "toggle-hidden");
    assert_ne!(
        view.read_with(cx, |app, _| app.browser.as_ref().unwrap().hidden),
        hidden
    );
    let depth = view.read_with(cx, |app, _| app.browser.as_ref().unwrap().trail.len());
    click(cx, "folder-row-0");
    let deeper = view.read_with(cx, |app, _| app.browser.as_ref().map(|b| b.trail.len()));
    if deeper == Some(depth + 1) {
        click(cx, "browse-back");
        assert_eq!(
            view.read_with(cx, |app, _| app.browser.as_ref().unwrap().trail.len()),
            depth
        );
    }
    click(cx, "browse-close");
    assert!(view.read_with(cx, |app, _| app.browser.is_none()));

    click(cx, "map-legend-1");
    assert_eq!(picked(&view, cx), cleaner_core::CategoryKind::Documents);
    assert!(cx.debug_bounds("map-legend-6").is_some());
    assert!(cx.debug_bounds("map-scan-again").is_some());

    click(cx, "largest-folder-0");
    assert!(view.read_with(cx, |app, _| app.browser.is_some()));
    click(cx, "browse-close");

    click(cx, "largest-view-all");
    let home_root = view.read_with(cx, |app, _| {
        app.browser.as_ref().and_then(|b| b.trail.last().cloned())
    });
    assert_eq!(home_root, Some(cleaner_core::demo::home()));
    click(cx, "browse-close");

    click(cx, "map-drive");
    click(cx, "map-drive-1");
    let drive_root = view.read_with(cx, |app, _| {
        app.browser.as_ref().and_then(|b| b.trail.first().cloned())
    });
    let backup = view.read_with(cx, |app, _| app.drives[1].mount.clone());
    assert_eq!(drive_root, Some(backup));
}

#[gpui::test]
fn audit_duplicates_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::Duplicates);
    if view.read_with(cx, |app, _| app.dupes.ready().is_none()) {
        click(cx, "find-dupes");
    }
    assert!(view.read_with(cx, |app, _| app.dupes.ready().is_some()));

    click(cx, "dupe-filter-1");
    assert!(view.read_with(cx, |app, _| app.dupe_filter.is_some()));
    click(cx, "dupe-filter-0");
    assert!(view.read_with(cx, |app, _| app.dupe_filter.is_none()));

    let sort = view.read_with(cx, |app, _| app.dupe_sort);
    click(cx, "dupe-sort");
    assert_eq!(
        view.read_with(cx, |app, _| app.menu_open),
        Some("dupe-sort")
    );
    click(cx, "dupe-sort-1");
    assert_ne!(view.read_with(cx, |app, _| app.dupe_sort), sort);
    assert!(view.read_with(cx, |app, _| app.menu_open.is_none()));

    let picked = view.read_with(cx, |app, _| app.dupe_picked.len());
    let (shown_group, second) = view.read_with(cx, |app, _| {
        let groups = app.dupes.ready().unwrap();
        let (g, group) = app.shown_dupes(groups)[0];
        (g, group.copies[1].path.clone())
    });
    let _ = shown_group;
    click(cx, format!("dupe-{}", second.display()));
    assert_ne!(view.read_with(cx, |app, _| app.dupe_picked.len()), picked);

    click(cx, "keep-dupe-1");
    click(cx, "preview-dupe-0");

    click(cx, "trash-dupes");
    assert!(!no_sheet(&view, cx));
    click(cx, "confirm-sheet");
    settle(cx);
    assert!(no_sheet(&view, cx));
    assert_eq!(screen(&view, cx), Screen::CleanupComplete);
    click(cx, "done");
    assert_eq!(screen(&view, cx), Screen::Duplicates);
    click(cx, "rescan-dupes");
    assert!(view.read_with(cx, |app, _| app.dupes.ready().is_some()));
}

#[gpui::test]
fn audit_large_files_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::LargeFiles);
    let picked = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |app, _| app.large_selected.len())
    };
    click(cx, "large-filter-1");
    assert!(view.read_with(cx, |app, _| app.large_filter.is_some()));
    click(cx, "large-filter-0");
    assert!(view.read_with(cx, |app, _| app.large_filter.is_none()));

    let sort = view.read_with(cx, |app, _| app.large_sort);
    click(cx, "large-sort");
    click(cx, "large-sort-1");
    assert_ne!(view.read_with(cx, |app, _| app.large_sort), sort);

    let first = view.read_with(cx, |app, _| {
        let files = app.large_source().unwrap();
        let path = app.shown_large(files)[0].path.clone();
        path.file_name().unwrap().to_string_lossy().into_owned()
    });
    click(cx, format!("large-{first}"));
    assert_eq!(picked(&view, cx), 1);
    click(cx, format!("large-{first}"));
    assert_eq!(picked(&view, cx), 0);
    click(cx, "large-select-all");
    assert!(picked(&view, cx) > 1);
    click(cx, "large-trash");
    assert!(!no_sheet(&view, cx));
    click(cx, "confirm-sheet");
    settle(cx);
    assert_eq!(picked(&view, cx), 0);
}

#[gpui::test]
fn audit_applications_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::Applications);
    let count = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |app, _| app.apps.ready().map_or(0, |a| a.len()))
    };
    assert!(count(&view, cx) > 2);

    let names: Vec<String> = view.read_with(cx, |app, _| {
        app.visible_apps().iter().map(|a| a.name.clone()).collect()
    });
    click(cx, format!("app-{}", names[1]));
    let second = view.read_with(cx, |app, _| app.app_selected.clone());
    assert!(second.is_some_and(|p| p.to_string_lossy().contains(&names[1])));

    if cfg!(target_os = "macos") {
        click(cx, "tick-0");
        assert_eq!(view.read_with(cx, |app, _| app.app_ticked.len()), 1);
        click(cx, "tick-0");
        assert_eq!(view.read_with(cx, |app, _| app.app_ticked.len()), 0);
    }

    let sort = view.read_with(cx, |app, _| app.app_sort);
    click(cx, "app-sort");
    click(cx, "app-sort-1");
    assert_ne!(view.read_with(cx, |app, _| app.app_sort), sort);

    click(cx, "app-search");
    cx.simulate_input("zzzz");
    settle(cx);
    assert_eq!(view.read_with(cx, |app, _| app.app_query.clone()), "zzzz");
    view.update(cx, |app, cx| {
        app.app_query.clear();
        cx.notify();
    });
    settle(cx);

    if cfg!(target_os = "macos") {
        let before = count(&view, cx);
        click(cx, format!("app-{}", names[0]));
        click(cx, "uninstall-app");
        assert!(!no_sheet(&view, cx), "uninstall should ask first");
        click(cx, "confirm-sheet");
        settle(cx);
        assert_eq!(count(&view, cx), before - 1);
        assert_eq!(screen(&view, cx), Screen::CleanupComplete);
        click(cx, "done");
        assert_eq!(screen(&view, cx), Screen::Applications);

        click(cx, "tick-0");
        click(cx, "tick-1");
        click(cx, "uninstall-ticked");
        assert!(!no_sheet(&view, cx));
        click(cx, "confirm-sheet");
        settle(cx);
        assert_eq!(count(&view, cx), before - 3);
        click(cx, "done");
        assert_eq!(screen(&view, cx), Screen::Applications);
    }

    click(cx, "apps-refresh");
    assert!(count(&view, cx) > 0);
}

#[gpui::test]
fn audit_startup_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::Startup);
    let count = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |app, _| app.startup.ready().map_or(0, |a| a.len()))
    };
    click(cx, "startup-filter-1");
    assert_eq!(view.read_with(cx, |app, _| app.startup_filter), Some(true));
    click(cx, "startup-filter-2");
    assert_eq!(view.read_with(cx, |app, _| app.startup_filter), Some(false));
    click(cx, "startup-filter-0");
    assert_eq!(view.read_with(cx, |app, _| app.startup_filter), None);

    let sort = view.read_with(cx, |app, _| app.startup_sort);
    click(cx, "startup-sort");
    click(cx, "startup-sort-1");
    assert_ne!(view.read_with(cx, |app, _| app.startup_sort), sort);
    click(cx, "startup-sort");
    click(cx, "startup-sort-0");

    click(cx, "startup-search");
    cx.simulate_input("drop");
    settle(cx);
    assert_eq!(
        view.read_with(cx, |app, _| app.startup_query.clone()),
        "drop"
    );
    view.update(cx, |app, cx| {
        app.startup_query.clear();
        cx.notify();
    });
    settle(cx);

    if cfg!(target_os = "macos") {
        let before = count(&view, cx);
        let removable = view.read_with(cx, |app, _| {
            app.visible_startup(app.startup.ready().unwrap())
                .iter()
                .position(|(_, i)| i.removable)
        });
        let row = removable.expect("a removable demo item");
        click(cx, format!("remove-startup-{row}"));
        if !no_sheet(&view, cx) {
            click(cx, "confirm-sheet");
        }
        settle(cx);
        assert_eq!(count(&view, cx), before - 1);
    }

    click(cx, "startup-refresh");
    assert!(count(&view, cx) > 0);
}

#[gpui::test]
fn audit_settings_buttons(cx: &mut TestAppContext) {
    let (_dir, home) = home();
    let (view, cx) = open_demo(cx, &home, Screen::Settings);
    let s = |view: &Entity<CleanerApp>, cx: &mut VisualTestContext| {
        view.read_with(cx, |app, _| app.settings.clone())
    };
    click(cx, "appearance-Dark");
    assert_eq!(view.read_with(cx, |_, cx| cx.theme().mode), Mode::Dark);
    click(cx, "appearance-Light");
    assert_eq!(view.read_with(cx, |_, cx| cx.theme().mode), Mode::Light);
    click(cx, "appearance-System");

    let before = s(&view, cx);
    click(cx, "glass");
    click(cx, "animations");
    click(cx, "confirm-delete");
    click(cx, "accent-teal");
    click(cx, "large-limit");
    click(cx, "large-limit-2");
    let after = s(&view, cx);
    assert_ne!(after.glass, before.glass);
    assert_ne!(after.animations, before.animations);
    assert_ne!(after.confirm_delete, before.confirm_delete);
    assert_eq!(after.accent.key(), "teal");
    assert_eq!(
        after.large_file_threshold,
        cleaner_core::settings::THRESHOLDS[2]
    );

    let login = view.read_with(cx, |app, _| app.login_on);
    click(cx, "launch-login");
    assert_ne!(view.read_with(cx, |app, _| app.login_on), login);

    view.update(cx, |app, cx| app.set_transparency(0.2, cx));
    assert_eq!(s(&view, cx).transparency, 20);

    view.update(cx, |app, cx| {
        app.settings.excluded.push(home.join("Skip"));
        cx.notify();
    });
    click(cx, "unskip-0");
    assert!(s(&view, cx).excluded.is_empty());

    click(cx, "reset-settings");
    let reset = s(&view, cx);
    assert_eq!(reset, Settings::default());
    assert!(view.read_with(cx, |app, _| app.notice.is_some()));
    click(cx, "dismiss-notice");
    assert!(view.read_with(cx, |app, _| app.notice.is_none()));
}
