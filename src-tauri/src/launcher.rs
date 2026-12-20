use crate::game::{Game, KONSOL_GAME_ID_VARIABLE, LaunchTarget};
use crate::search_path::is_on_path;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

const GAME_MODE: &str = "gamemoderun";

pub fn launch(game: &Game) -> Result<(), String> {
    let arguments = if game.installed {
        command_line(&game.launch)
    } else {
        match &game.install_command {
            Some(command) => command.clone(),
            None => install_command_line(&game.launch)?,
        }
    };
    spawn(game, arguments)
}

pub fn uninstall(game: &Game) -> Result<(), String> {
    let arguments = match &game.launch {
        LaunchTarget::SteamApp(app_id) => {
            vec!["steam".into(), format!("steam://uninstall/{app_id}")]
        }
        LaunchTarget::Heroic { .. } => vec!["heroic".into()],
        LaunchTarget::Program(_) | LaunchTarget::Command { .. } => {
            return Err(
                "Konsol sait pas désinstaller ce jeu, supprime son dossier à la main.".to_string(),
            );
        }
    };
    spawn(game, arguments)
}

fn spawn(game: &Game, arguments: Vec<String>) -> Result<(), String> {
    let (program, rest) = arguments
        .split_first()
        .ok_or("Ce jeu n'a pas de commande de lancement.")?;
    let mut command = Command::new(program);
    command
        .args(rest)
        .env(KONSOL_GAME_ID_VARIABLE, &game.id)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    if let Some(directory) = working_directory(&game.launch) {
        command.current_dir(directory);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Impossible de lancer le jeu : {error}"))?;
    thread::spawn(move || child.wait());
    Ok(())
}

pub fn command_line(target: &LaunchTarget) -> Vec<String> {
    match target {
        LaunchTarget::SteamApp(app_id) => vec![
            "steam".into(),
            "-silent".into(),
            format!("steam://rungameid/{app_id}"),
        ],
        LaunchTarget::Heroic { runner, app_name } => vec![
            "heroic".into(),
            "--no-gui".into(),
            format!("heroic://launch?appName={app_name}&runner={runner}"),
        ],
        LaunchTarget::Program(path) => with_game_mode(
            vec![path.to_string_lossy().into_owned()],
            is_on_path(GAME_MODE),
        ),
        LaunchTarget::Command { arguments, .. } => {
            with_game_mode(arguments.clone(), is_on_path(GAME_MODE))
        }
    }
}

fn with_game_mode(arguments: Vec<String>, available: bool) -> Vec<String> {
    let already_wrapped = arguments
        .iter()
        .any(|argument| Path::new(argument).file_name() == Some(GAME_MODE.as_ref()));
    if !available || already_wrapped || arguments.is_empty() {
        return arguments;
    }
    std::iter::once(GAME_MODE.to_string())
        .chain(arguments)
        .collect()
}

fn install_command_line(target: &LaunchTarget) -> Result<Vec<String>, String> {
    match target {
        LaunchTarget::SteamApp(app_id) => {
            Ok(vec!["steam".into(), format!("steam://install/{app_id}")])
        }
        LaunchTarget::Heroic { runner, app_name } => Ok(vec![
            "heroic".into(),
            format!("heroic://launch?appName={app_name}&runner={runner}"),
        ]),
        LaunchTarget::Program(_) | LaunchTarget::Command { .. } => {
            Err("Ce jeu n'est pas installé.".to_string())
        }
    }
}

fn working_directory(target: &LaunchTarget) -> Option<PathBuf> {
    match target {
        LaunchTarget::Program(path) => path.parent().map(Path::to_path_buf),
        LaunchTarget::Command {
            working_directory, ..
        } => working_directory
            .clone()
            .filter(|directory| directory.is_dir()),
        LaunchTarget::SteamApp(_) | LaunchTarget::Heroic { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_store_launchers_out_of_sight() {
        assert_eq!(
            command_line(&LaunchTarget::SteamApp("250900".into())),
            ["steam", "-silent", "steam://rungameid/250900"]
        );
        assert_eq!(
            command_line(&LaunchTarget::Heroic {
                runner: "gog",
                app_name: "1423049311".into()
            })[1],
            "--no-gui"
        );
    }

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn runs_direct_games_through_game_mode() {
        assert_eq!(
            with_game_mode(words("env WINEPREFIX=/p umu-run /p/RDR2.exe"), true),
            words("gamemoderun env WINEPREFIX=/p umu-run /p/RDR2.exe")
        );
    }

    #[test]
    fn wraps_a_game_only_once() {
        for line in [
            "gamemoderun /games/skate3",
            "env LD_PRELOAD=/fix.so gamemoderun /games/skate3",
            "/usr/bin/gamemoderun /games/skate3",
        ] {
            assert_eq!(with_game_mode(words(line), true), words(line));
        }
    }

    #[test]
    fn launches_without_game_mode_when_it_is_missing() {
        assert_eq!(
            with_game_mode(words("/games/skate3"), false),
            words("/games/skate3")
        );
        assert!(with_game_mode(Vec::new(), true).is_empty());
    }
}
