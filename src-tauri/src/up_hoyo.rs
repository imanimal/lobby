//! HoYoPlay updates: HoYoPlay updates games by itself when its "silent update" setting is on, so nogames starts it on a
//! hidden desktop and waits for the game's config.ini to carry the new version.


use crate::hidden::{Plan, Step};
use crate::model::Status;
use crate::updates::Check;
use std::path::{Path, PathBuf};
use std::time::Duration;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

/// HoYoPlay's folder: the global build keeps it under Cognosphere, the Chinese one under miHoYo.
fn install_dir(cn: bool) -> Option<PathBuf> {
    let roots: &[&str] = if cn { &[r"Software\miHoYo\HYP\1_1", r"Software\miHoYo\HYP\1_0"] } else { &[r"Software\Cognosphere\HYP\1_0"] };
    roots.iter().find_map(|r| {
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r).ok()?;
        let p = PathBuf::from(k.get_value::<String, _>("InstallPath").ok()?.trim());
        p.join("launcher.exe").exists().then_some(p)
    })
}

/// What HoYoPlay's main button says while a game has an update waiting, in the languages it ships.
const UPDATE: &[&str] = &["Update", "Update Game", "Update Now", "更新", "更新游戏", "アップデート", "업데이트", "Обновить", "Actualizar", "Mettre à jour", "Aktualisieren", "Atualizar"];

/// Updates one game with no launcher window. Blocks until it has finished or failed. `tell` gets each change.
pub fn update(check: &Check, dir: Option<&Path>, tell: &(dyn Fn(Status) + Send + Sync)) -> Result<(), String> {
    let Check::Hoyo { biz, cn, have } = check else { return Err("This isn't a HoYoPlay game.".into()) };
    let dir = dir.ok_or("nogames doesn't know where this game is.")?;
    let home = install_dir(*cn).ok_or("HoYoPlay isn't installed.")?;
    if crate::hidden::running("HYP.exe", None) || crate::hidden::running("launcher.exe", Some(&home)) {
        return Err("HoYoPlay is open. Update the game there, or close HoYoPlay and try again.".into());
    }
    let ini = check.files(Some(dir)).into_iter().next().ok_or("nogames doesn't know where this game's version is.")?;
    let plan = Plan {
        launcher: "HoYoPlay",
        exe: home.join("launcher.exe"),
        args: format!("--game={biz}"),
        watch: vec![(dir.to_path_buf(), true)],
        begin: Duration::from_secs(3 * 60),
        hint: "It may be waiting on something only its window can show, like a sign-in.",
        // with its silent update setting on it starts by itself; pressing Update covers the setting being off
        press: Some((UPDATE, home.clone())),
    };
    crate::hidden::update(plan, tell, |changed| {
        let version = crate::sources::ini_value(&ini, "game_version");
        if version.as_deref().is_some_and(|v| v != have) {
            return Step::Done;
        }
        match changed {
            // a rewrite of config.ini with the same version isn't the update
            Some(p) if p != ini && !p.is_dir() => Step::Going(Status { state: "downloading".into(), ..Default::default() }),
            _ => Step::Nothing,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `update` on the first HoYoPlay game installed here, printing each status.
    /// `cargo test up_hoyo -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn up_hoyo_live() {
        for f in crate::sources::hoyoplay(&crate::sources::programs()) {
            let Some(check) = f.check.clone() else { continue };
            println!("{} ({check:?})", f.name);
            let r = update(&check, f.dir.as_deref(), &|st| println!("  {st:?}"));
            println!("  -> {r:?}");
            break;
        }
    }

    /// Starts HoYoPlay hidden, lists its windows, and closes it, checking nothing is left running.
    #[test]
    #[ignore]
    fn up_hoyo_hidden() {
        let home = install_dir(false).expect("HoYoPlay installed");
        assert!(!crate::hidden::running("HYP.exe", None), "HoYoPlay is open");
        let (tx, rx) = std::sync::mpsc::channel();
        let h = crate::hidden::Hidden::start(&home.join("launcher.exe"), "", move || tx.send(()).unwrap()).unwrap();
        // HoYoPlay takes a few seconds to show its window; this test only looks once
        std::thread::sleep(Duration::from_secs(20));
        let ws = h.windows();
        for w in ws.iter().filter(|w| w.visible) {
            println!("{w:?}");
        }
        assert!(ws.iter().any(|w| w.visible && w.title == "HoYoPlay"));
        h.close();
        rx.recv_timeout(Duration::from_secs(5)).expect("its processes ended");
        assert!(!crate::hidden::running("HYP.exe", None));
    }
}
