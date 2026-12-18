use super::{rockstar, ubisoft};
use crate::achievements::rdr2;
use crate::game::{AchievementSource, Game, GameSource, LaunchTarget, ProcessMarker};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const DEFAULT_FOLDERS: [&str; 2] = ["Games", "Jeux"];
const EMULATOR_STATS_FILE: &str = "SteamData/user_stats.ini";
const MAX_DEPTH: usize = 2;
const SKIPPED_FILES: [&str; 37] = [
    "unins",
    "setup",
    "install",
    "crash",
    "redist",
    "dxsetup",
    "launcher",
    "update",
    "helper",
    "config",
    "benchmark",
    "server",
    "report",
    "cef",
    "webhelper",
    "7z",
    "python",
    "java",
    "dotnet",
    "notification",
    "overlay",
    "touchup",
    "cleanup",
    "handler",
    "repair",
    "register",
    "prereq",
    "easyanticheat",
    "battleye",
    "be_service",
    "vc_",
    "sfv",
    "editor",
    "patch",
    "uploader",
    "tool",
    "unity",
];
const SKIPPED_FOLDERS: [&str; 27] = [
    "galaxy",
    "launcher",
    "ea app",
    "social club",
    "ea desktop",
    "epic games",
    "uplay",
    "steam",
    "battle.net",
    "origin",
    "microsoft",
    "windows",
    "internet explorer",
    "common files",
    "heroic",
    "backup",
    "saves",
    "mods",
    "redist",
    "directx",
    "dotnet",
    "support",
    "installer",
    "engine",
    "prerequisites",
    "_commonredist",
    "traduction",
];
const PUBLISHER_FOLDERS: [&str; 6] = [
    "rockstar games",
    "electronic arts",
    "ea games",
    "ubisoft",
    "bethesda softworks",
    "2k games",
];
const PREFIX_GAME_FOLDERS: [&str; 4] =
    ["Games", "GOG Games", "Program Files", "Program Files (x86)"];

struct GameFolder {
    directory: PathBuf,
    wine_prefix: Option<PathBuf>,
    rockstar_launcher: Option<PathBuf>,
}

const ROCKSTAR_FOLDER: &str = "rockstar games";

pub fn default_folders(home: &Path) -> Vec<PathBuf> {
    DEFAULT_FOLDERS
        .iter()
        .map(|name| home.join(name))
        .filter(|path| path.is_dir())
        .collect()
}

pub fn scan(folders: &[PathBuf], known_targets: &HashSet<PathBuf>) -> Vec<Game> {
    let found: Vec<GameFolder> = folders
        .iter()
        .flat_map(|folder| game_folders(folder, 0))
        .collect();
    let mut games: Vec<Game> = found
        .iter()
        .filter_map(|folder| {
            let Some(executable) = main_executable(&folder.directory) else {
                return rockstar_folder_to_install(folder);
            };
            let canonical = fs::canonicalize(&executable).unwrap_or_else(|_| executable.clone());
            if known_targets.contains(&canonical) {
                return None;
            }
            Some(game_from_folder(folder, &executable))
        })
        .collect();
    let owned = owned_rockstar_games(&found, &games);
    games.extend(owned);
    games
}

pub fn rockstar_watched_paths(folders: &[PathBuf]) -> Vec<PathBuf> {
    rockstar_installs(
        &folders
            .iter()
            .flat_map(|folder| game_folders(folder, 0))
            .collect::<Vec<_>>(),
    )
    .iter()
    .filter_map(|(_, prefix)| drive_c(prefix))
    .flat_map(|drive| rockstar::watched_paths(&drive))
    .collect()
}

fn wine_prefixes(folder: &Path, depth: usize) -> Vec<PathBuf> {
    visible_directories(folder)
        .into_iter()
        .flat_map(|directory| {
            if drive_c(&directory).is_some() {
                vec![directory]
            } else if depth == 0 {
                wine_prefixes(&directory, depth + 1)
            } else {
                Vec::new()
            }
        })
        .collect()
}

fn ubisoft_prefixes(folders: &[PathBuf]) -> Vec<(PathBuf, PathBuf, PathBuf)> {
    folders
        .iter()
        .flat_map(|folder| wine_prefixes(folder, 0))
        .filter_map(|prefix| {
            let drive = drive_c(&prefix)?;
            let launcher = ubisoft::launcher(&drive)?;
            Some((prefix, drive, launcher))
        })
        .collect()
}

pub fn ubisoft_watched_paths(folders: &[PathBuf]) -> Vec<PathBuf> {
    ubisoft_prefixes(folders)
        .iter()
        .map(|(prefix, _, _)| ubisoft::registry_file(prefix))
        .collect()
}

pub fn ubisoft_games(folders: &[PathBuf]) -> Vec<Game> {
    ubisoft_prefixes(folders)
        .iter()
        .flat_map(|(prefix, drive, launcher)| {
            ubisoft::installs(prefix, drive).into_iter().map(|install| {
                let title = install
                    .directory
                    .file_name()
                    .map(|name| pretty_title(&name.to_string_lossy()))
                    .unwrap_or_default();
                ubisoft::game(&install, title, launch_command(launcher, Some(prefix)))
            })
        })
        .collect()
}

fn rockstar_installs(found: &[GameFolder]) -> Vec<(PathBuf, PathBuf)> {
    let mut installs: Vec<(PathBuf, PathBuf)> = Vec::new();
    for folder in found {
        if let (Some(launcher), Some(prefix)) = (&folder.rockstar_launcher, &folder.wine_prefix)
            && !installs.iter().any(|(known, _)| known == launcher)
        {
            installs.push((launcher.clone(), prefix.clone()));
        }
    }
    installs
}

fn owned_rockstar_games(found: &[GameFolder], listed: &[Game]) -> Vec<Game> {
    let mut seen_titles: HashSet<String> = listed.iter().map(|game| compact(&game.title)).collect();
    let mut games = Vec::new();
    for (launcher, prefix) in rockstar_installs(found) {
        let Some(drive) = drive_c(&prefix) else {
            continue;
        };
        for owned in rockstar::owned_titles(&drive) {
            if seen_titles.insert(compact(owned.title)) {
                games.push(rockstar_game_to_install(
                    format!("rockstar:{}", owned.code),
                    owned.title.to_string(),
                    &launcher,
                    &prefix,
                ));
            }
        }
    }
    games
}

fn is_skipped(name: &str, words: &[&str]) -> bool {
    let name = name.to_lowercase();
    words.iter().any(|word| name.contains(word))
}

fn visible_directories(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| !name.starts_with('.') && !is_skipped(name, &SKIPPED_FOLDERS))
        })
        .collect()
}

fn is_rockstar(directory: &Path) -> bool {
    directory
        .file_name()
        .is_some_and(|name| name.to_string_lossy().to_lowercase() == ROCKSTAR_FOLDER)
}

fn rockstar_folder_to_install(folder: &GameFolder) -> Option<Game> {
    let launcher = folder.rockstar_launcher.as_deref()?;
    let prefix = folder.wine_prefix.as_deref()?;
    let name = folder.directory.file_name()?.to_string_lossy().into_owned();
    Some(rockstar_game_to_install(
        format!("folder:{}", folder.directory.display()),
        pretty_title(&name),
        launcher,
        prefix,
    ))
}

fn rockstar_game_to_install(id: String, title: String, launcher: &Path, prefix: &Path) -> Game {
    let mut game = Game::launched_by_konsol(
        id,
        title,
        GameSource::Rockstar,
        LaunchTarget::Program(launcher.to_path_buf()),
    );
    game.installed = false;
    game.install_command = Some(launch_command(launcher, Some(prefix)));
    game
}

fn is_publisher(directory: &Path) -> bool {
    directory
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .is_some_and(|name| PUBLISHER_FOLDERS.contains(&name.as_str()))
}

fn drive_c(prefix: &Path) -> Option<PathBuf> {
    ["drive_c", "pfx/drive_c"]
        .iter()
        .map(|relative| prefix.join(relative))
        .find(|path| path.is_dir())
}

fn game_folders(folder: &Path, depth: usize) -> Vec<GameFolder> {
    let mut found = Vec::new();
    for directory in visible_directories(folder) {
        if let Some(drive) = drive_c(&directory) {
            found.extend(
                PREFIX_GAME_FOLDERS
                    .iter()
                    .flat_map(|name| visible_directories(&drive.join(name)))
                    .flat_map(|candidate| {
                        let launcher = is_rockstar(&candidate)
                            .then(|| candidate.join("Launcher/Launcher.exe"))
                            .filter(|launcher| launcher.is_file());
                        if is_publisher(&candidate) {
                            visible_directories(&candidate)
                                .into_iter()
                                .map(|child| (child, launcher.clone()))
                                .collect()
                        } else {
                            vec![(candidate, None)]
                        }
                    })
                    .map(|(game_directory, rockstar_launcher)| GameFolder {
                        directory: game_directory,
                        wine_prefix: Some(directory.clone()),
                        rockstar_launcher,
                    }),
            );
        } else if depth == 0
            && visible_directories(&directory)
                .iter()
                .any(|child| drive_c(child).is_some())
        {
            found.extend(game_folders(&directory, depth + 1));
        } else {
            found.push(GameFolder {
                directory,
                wine_prefix: None,
                rockstar_launcher: None,
            });
        }
    }
    found
}

fn is_native_executable(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if name.ends_with(".so") || name.contains(".so.") {
        return false;
    }
    let executable =
        fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0);
    let mut magic = [0u8; 4];
    executable
        && File::open(path)
            .and_then(|mut file| file.read_exact(&mut magic))
            .is_ok()
        && magic == *b"\x7fELF"
}

struct Candidate {
    path: PathBuf,
    depth: usize,
    size: u64,
}

fn executables(directory: &Path, depth: usize) -> Vec<Candidate> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name.starts_with('.') || kind.is_symlink() {
            continue;
        }
        if kind.is_file() {
            let windows = name.ends_with(".exe");
            if !is_skipped(&name, &SKIPPED_FILES) && (windows || is_native_executable(&path)) {
                let size = entry.metadata().map_or(0, |metadata| metadata.len());
                found.push(Candidate { path, depth, size });
            }
        } else if kind.is_dir() && depth < MAX_DEPTH && !is_skipped(&name, &SKIPPED_FOLDERS) {
            found.extend(executables(&path, depth + 1));
        }
    }
    found
}

fn compact(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn main_executable(directory: &Path) -> Option<PathBuf> {
    let folder_name = compact(&directory.file_name()?.to_string_lossy());
    let name_matches = |candidate: &Candidate| {
        let stem = candidate
            .path
            .file_stem()
            .map(|stem| compact(&stem.to_string_lossy()))
            .unwrap_or_default();
        !stem.is_empty() && (folder_name.contains(&stem) || stem.contains(&folder_name))
    };
    executables(directory, 0)
        .into_iter()
        .max_by_key(|candidate| {
            let starts_with_play = candidate
                .path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().to_lowercase().starts_with("play"));
            (
                name_matches(candidate),
                starts_with_play,
                MAX_DEPTH - candidate.depth,
                candidate.size,
            )
        })
        .map(|candidate| candidate.path)
}

pub fn pretty_title(directory_name: &str) -> String {
    let spaced: String = directory_name
        .chars()
        .map(|character| {
            if character == '_' || character == '-' {
                ' '
            } else {
                character
            }
        })
        .collect();
    let mut title = String::new();
    let mut previous: Option<char> = None;
    for character in spaced.chars() {
        if let Some(before) = previous
            && (before.is_lowercase() || before.is_ascii_digit())
            && character.is_uppercase()
        {
            title.push(' ');
        }
        title.push(character);
        previous = Some(character);
    }
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn launch_command(executable: &Path, wine_prefix: Option<&Path>) -> Vec<String> {
    let path = executable.to_string_lossy().into_owned();
    let is_windows = path.to_lowercase().ends_with(".exe");
    if !is_windows {
        return vec![path];
    }
    let mut command = vec!["env".to_string()];
    if let Some(prefix) = wine_prefix {
        command.push(format!("WINEPREFIX={}", prefix.display()));
        if let Some(proton) = proton_that_last_ran(prefix) {
            command.push(format!("PROTONPATH={}", proton.display()));
        }
    }
    if which("umu-run") {
        command.extend(["GAMEID=umu-default".to_string(), "umu-run".to_string()]);
    } else {
        command.push("wine".to_string());
    }
    command.push(path);
    command
}

fn proton_that_last_ran(wine_prefix: &Path) -> Option<PathBuf> {
    let config_info = fs::read_to_string(wine_prefix.join("config_info")).ok()?;
    let fonts_directory = config_info.lines().nth(1)?;
    let proton_root = PathBuf::from(fonts_directory.split_once("/files/")?.0);
    proton_root.join("proton").is_file().then_some(proton_root)
}

fn which(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|directory| directory.join(program).is_file())
    })
}

fn achievement_source(directory: &Path) -> Option<AchievementSource> {
    let emulator_stats = directory.join(EMULATOR_STATS_FILE);
    if emulator_stats.is_file() {
        return Some(AchievementSource::EmulatorStats {
            path: emulator_stats,
        });
    }
    let rdr2_progress = directory.join(rdr2::PROGRESS_FILE);
    rdr2_progress
        .is_file()
        .then_some(AchievementSource::Rdr2Mod {
            path: rdr2_progress,
        })
}

fn game_from_folder(folder: &GameFolder, executable: &Path) -> Game {
    let name = folder
        .directory
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let location = executable.to_string_lossy().into_owned();
    let source = if folder.rockstar_launcher.is_some() {
        GameSource::Rockstar
    } else {
        GameSource::Desktop
    };
    let mut game = Game::launched_by_konsol(
        format!("folder:{}", folder.directory.display()),
        pretty_title(&name),
        source,
        LaunchTarget::Command {
            arguments: launch_command(executable, folder.wine_prefix.as_deref()),
            working_directory: executable.parent().map(Path::to_path_buf),
        },
    );
    game.details.location = Some(location.clone());
    game.achievement_source = executable.parent().and_then(achievement_source);
    game.also_running_when(ProcessMarker::Mentions(location))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_executable(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn finds_native_and_prefixed_games_but_skips_tools_and_launchers() {
        let root = std::env::temp_dir().join(format!("konsol-folders-{}", std::process::id()));
        let games = root.join("Games");
        write_executable(&games.join("Skate3Recomp/Linux/skate3"), b"\x7fELF-game");
        write_executable(&games.join("Skate3Recomp/Linux/crash_reporter"), b"\x7fELF");
        write_executable(
            &games.join("prefixes/sss/drive_c/Games/SSS2037/game.exe"),
            b"MZ",
        );
        write_executable(
            &games.join("prefixes/sss/drive_c/Games/SSS2037/unins000.exe"),
            b"MZ",
        );
        write_executable(
            &games.join("prefixes/gog/drive_c/Program Files (x86)/GOG Galaxy/GalaxyClient.exe"),
            b"MZ",
        );
        write_executable(&games.join("sims4-saves-backup/readme.txt"), b"x");
        let rockstar = games.join("prefixes/rockstar/drive_c/Program Files/Rockstar Games");
        write_executable(&rockstar.join("Grand Theft Auto V/PlayGTAV.exe"), b"MZ");
        write_executable(
            &rockstar.join("Grand Theft Auto V/GTA5.exe"),
            b"MZ-bigger-binary",
        );
        write_executable(&rockstar.join("Launcher/Launcher.exe"), b"MZ");
        write_executable(&rockstar.join("Red Dead Redemption 2/mods.txt"), b"x");

        let found = scan(std::slice::from_ref(&games), &HashSet::new());
        let titles: Vec<&str> = found.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(found.len(), 4, "{titles:?}");
        let red_dead = found
            .iter()
            .find(|game| game.title == "Red Dead Redemption 2")
            .expect("Red Dead Redemption 2 to install");
        assert!(!red_dead.installed);
        assert_eq!(red_dead.source, GameSource::Rockstar);
        let gta = found
            .iter()
            .find(|game| game.title == "Grand Theft Auto V")
            .expect("GTA V");
        assert!(
            gta.details
                .location
                .as_deref()
                .is_some_and(|path| path.ends_with("PlayGTAV.exe"))
        );
        assert!(titles.contains(&"Skate3 Recomp"));
        assert!(titles.contains(&"SSS2037"));
        let sss = found.iter().find(|game| game.title == "SSS2037").unwrap();
        let LaunchTarget::Command { arguments, .. } = &sss.launch else {
            panic!("expected a command");
        };
        assert!(
            arguments
                .iter()
                .any(|argument| argument.starts_with("WINEPREFIX="))
        );

        let known: HashSet<PathBuf> =
            [fs::canonicalize(games.join("Skate3Recomp/Linux/skate3")).unwrap()].into();
        assert_eq!(scan(&[games], &known).len(), 3);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn turns_folder_names_into_titles() {
        assert_eq!(pretty_title("Skate3Recomp"), "Skate3 Recomp");
        assert_eq!(
            pretty_title("hollow_knight-silksong"),
            "hollow knight silksong"
        );
    }

    #[test]
    fn launches_a_prefix_with_the_proton_that_last_ran_it() {
        let root = std::env::temp_dir().join(format!("konsol-proton-{}", std::process::id()));
        let proton = root.join("compatibilitytools.d/GE-Proton10-34");
        let prefix = root.join("prefixes/rockstar");
        write_executable(&proton.join("proton"), b"#!");
        fs::create_dir_all(&prefix).unwrap();
        fs::write(
            prefix.join("config_info"),
            format!("GE-Proton10-34\n{}/files/share/fonts/\n", proton.display()),
        )
        .unwrap();
        let command = launch_command(&prefix.join("drive_c/game.exe"), Some(&prefix));
        assert!(command.contains(&format!("PROTONPATH={}", proton.display())));
        fs::remove_dir_all(&proton).unwrap();
        let command = launch_command(&prefix.join("drive_c/game.exe"), Some(&prefix));
        assert!(
            !command
                .iter()
                .any(|argument| argument.starts_with("PROTONPATH="))
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
