use cleaner_core::scan::{Locations, Progress};
use cleaner_core::units::{format_bytes, format_count};

fn main() {
    let Some(locations) = Locations::current() else {
        eprintln!("could not find the home folder");
        std::process::exit(1);
    };
    let progress = Progress::default();
    let Ok(summary) = locations.scan(&progress) else {
        eprintln!("scan cancelled");
        std::process::exit(1);
    };

    println!(
        "{} files in {:.1}s, {} folders skipped\n",
        format_count(summary.files),
        summary.elapsed.as_secs_f32(),
        format_count(summary.skipped)
    );
    for category in &summary.categories {
        println!(
            "{:<14}{:>10}",
            category.kind.label(),
            format_bytes(category.bytes)
        );
        for item in &category.items {
            println!("    {:<30}{:>10}", item.name, format_bytes(item.bytes));
        }
    }
    let r = summary.reclaimable;
    println!(
        "\njunk {}  caches {}  large files {} ({})",
        format_bytes(r.junk),
        format_bytes(r.caches),
        format_bytes(r.large_files),
        summary.large_files.len()
    );
    for file in summary.large_files.iter().take(5) {
        println!(
            "    {:>10}  {}",
            format_bytes(file.bytes),
            file.path.display()
        );
    }
}
