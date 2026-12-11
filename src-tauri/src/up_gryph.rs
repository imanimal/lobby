#![allow(dead_code)] // not offered: GRYPHLINK shows no button names to press, and whether it updates by itself is unproven
//! GRYPHLINK updates: nogames starts GRYPHLINK on a hidden desktop and waits for the game's file list (game_files) to
//! change. Its settings are encrypted, so whether it updates games by itself can only be seen by trying.


use crate::hidden::{Plan, Step};
use crate::model::Status;
use crate::updates::Check;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// GRYPHLINK's folder, from its uninstall entry.
/// What GRYPHLINK's button says while a game has an update waiting, in the languages it ships.
const UPDATE: &[&str] = &["Update", "Update Now", "Update Game", "更新", "立即更新", "更新游戏", "アップデート", "업데이트"];

fn install_dir() -> Option<PathBuf> {
    crate::sources::programs().into_iter().find(|p| p.name.eq_ignore_ascii_case("GRYPHLINK")).and_then(|p| p.dir).filter(|d| d.join("Launcher.exe").exists())
}

/// Updates one game with no launcher window. Blocks until it has finished or failed. `tell` gets each change.
pub fn update(check: &Check, dir: Option<&Path>, tell: &(dyn Fn(Status) + Send + Sync)) -> Result<(), String> {
    let Check::Gryph { have, .. } = check else { return Err("This isn't a GRYPHLINK game.".into()) };
    let dir = dir.ok_or("nogames doesn't know where this game is.")?;
    let home = install_dir().ok_or("GRYPHLINK isn't installed.")?;
    // Launcher.exe hands over to Games.exe in its version folder; both names are common, so only ones in its folder count
    if crate::hidden::running("Games.exe", Some(&home)) || crate::hidden::running("Launcher.exe", Some(&home)) {
        return Err("GRYPHLINK is open. Update the game there, or close GRYPHLINK and try again.".into());
    }
    let list = check.files(Some(dir)).into_iter().next().ok_or("nogames doesn't know where this game's version is.")?;
    // GRYPHLINK writes its own note here each time it starts, update or not
    let own = dir.join(r"U8Data\config");
    let plan = Plan {
        launcher: "GRYPHLINK",
        exe: home.join("Launcher.exe"),
        args: String::new(),
        watch: vec![(dir.to_path_buf(), true)],
        begin: Duration::from_secs(3 * 60),
        hint: "nogames couldn't find its Update button.",
        press: Some((UPDATE, home.clone())),
    };
    crate::hidden::update(plan, tell, |changed| {
        let now = std::fs::read(&list).ok().map(|b| crate::updates::md5_hex(&b));
        if now.as_deref().is_some_and(|m| !m.eq_ignore_ascii_case(have)) {
            return Step::Done;
        }
        match changed {
            Some(p) if p != list && !p.starts_with(&own) && !p.is_dir() => Step::Going(Status { state: "downloading".into(), ..Default::default() }),
            _ => Step::Nothing,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `update` on each GRYPHLINK game installed here, printing each status.
    /// `cargo test up_gryph -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn up_gryph_live() {
        for f in crate::sources::gryphlink(&crate::sources::programs()) {
            let Some(check) = f.check.clone() else { continue };
            println!("{} ({check:?})", f.name);
            let r = update(&check, f.dir.as_deref(), &|st| println!("  {st:?}"));
            println!("  -> {r:?}");
        }
        let home = install_dir().unwrap();
        assert!(!crate::hidden::running("Games.exe", Some(&home)), "GRYPHLINK was left running");
    }
}
