//! Prints how well the recognition works on the real library folders. It changes no file.
use taiga_core::{folders, recognition::Recognizer, v1};

fn main() -> Result<(), String> {
    let data = v1::load(&v1::default_dir().ok_or("No data folder")?)?;
    println!("{} anime, {} entries", data.anime.len(), data.count(None));
    let recognizer = Recognizer::new(&data);
    let roots: Vec<_> = data
        .library_folders
        .iter()
        .filter_map(|f| {
            folders::scan(f, &recognizer)
                .map_err(|e| eprintln!("{e}"))
                .ok()
        })
        .collect();
    let (mut known, mut unknown) = (0, std::collections::BTreeMap::new());
    for root in &roots {
        root.visit(&mut |item| match &item.video {
            Some(v) if v.anime_id == 0 => {
                unknown
                    .entry(v.title.clone())
                    .or_insert((0, item.name.clone()))
                    .0 += 1
            }
            Some(_) => known += 1,
            None => {}
        });
    }
    println!("{known} files known, unknown titles:");
    for (title, (count, example)) in unknown {
        println!("{count:4}  {title}  [{example}]");
    }
    println!("{} next episodes", folders::playable(&data, &roots).len());
    Ok(())
}
