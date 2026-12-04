use crate::game::{Game, GameSource, LaunchTarget, ProcessMarker};
use std::fs;
use std::path::{Path, PathBuf};

const LAUNCHER_RELATIVE_PATH: &str =
    "Program Files (x86)/Ubisoft/Ubisoft Game Launcher/UbisoftConnect.exe";
const INSTALLS_KEY: &str = "[software\\\\wow6432node\\\\ubisoft\\\\launcher\\\\installs\\\\";
const INSTALL_DIR_VALUE: &str = "\"InstallDir\"=\"";

#[derive(Debug, PartialEq, Eq)]
pub struct UbisoftInstall {
    pub id: String,
    pub directory: PathBuf,
    pub windows_directory: String,
}

pub fn launcher(drive: &Path) -> Option<PathBuf> {
    Some(drive.join(LAUNCHER_RELATIVE_PATH)).filter(|path| path.is_file())
}

pub fn registry_file(prefix: &Path) -> PathBuf {
    let nested = prefix.join("pfx/system.reg");
    if nested.is_file() {
        nested
    } else {
        prefix.join("system.reg")
    }
}

pub fn installs(prefix: &Path, drive: &Path) -> Vec<UbisoftInstall> {
    fs::read_to_string(registry_file(prefix))
        .map(|registry| parse_installs(&registry, drive))
        .unwrap_or_default()
        .into_iter()
        .filter(|install| install.directory.is_dir())
        .collect()
}

fn parse_installs(registry: &str, drive: &Path) -> Vec<UbisoftInstall> {
    let mut found = Vec::new();
    let mut current_id: Option<String> = None;
    for line in registry.lines() {
        if line.starts_with('[') {
            current_id = line
                .to_lowercase()
                .strip_prefix(INSTALLS_KEY)
                .and_then(|rest| rest.split(']').next())
                .filter(|id| {
                    !id.is_empty() && id.chars().all(|character| character.is_ascii_digit())
                })
                .map(str::to_string);
            continue;
        }
        let (Some(id), Some(value)) = (&current_id, line.strip_prefix(INSTALL_DIR_VALUE)) else {
            continue;
        };
        let value = value.trim_end_matches('"');
        if let Some(directory) = unix_path(value, drive) {
            found.push(UbisoftInstall {
                id: id.clone(),
                directory,
                windows_directory: windows_path(value),
            });
        }
    }
    found
}

fn windows_path(registry_value: &str) -> String {
    registry_value
        .replace("\\\\", "\\")
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string()
}

fn unix_path(windows_path: &str, drive: &Path) -> Option<PathBuf> {
    let normalized = windows_path.replace("\\\\", "/").replace('\\', "/");
    let relative = normalized
        .strip_prefix("C:/")
        .or_else(|| normalized.strip_prefix("c:/"))?;
    let relative = relative.trim_end_matches('/');
    (!relative.is_empty()).then(|| drive.join(relative))
}

pub fn game(install: &UbisoftInstall, title: String, mut command: Vec<String>) -> Game {
    command.push(format!("uplay://launch/{}/0", install.id));
    let location = install.directory.to_string_lossy().into_owned();
    let mut game = Game::launched_by_konsol(
        format!("ubisoft:{}", install.id),
        title,
        GameSource::Ubisoft,
        LaunchTarget::Command {
            arguments: command,
            working_directory: None,
        },
    );
    game.details.location = Some(location.clone());
    game.also_running_when(ProcessMarker::AnyOf(vec![
        ProcessMarker::Mentions(location),
        ProcessMarker::Mentions(install.windows_directory.clone()),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_install_directories_from_the_registry() {
        let registry = "[Software\\\\Wow6432Node\\\\Ubisoft\\\\Launcher\\\\Installs\\\\635] 1733000000\n\
            #time=1db\n\
            \"InstallDir\"=\"C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Far Cry 5/\"\n\
            \"Language\"=\"fr-FR\"\n\
            \n\
            [Software\\\\Wow6432Node\\\\Ubisoft\\\\Launcher] 1733000000\n\
            \"InstallDir\"=\"C:\\\\Other\\\\\"\n";
        let drive = Path::new("/prefix/drive_c");
        assert_eq!(
            parse_installs(registry, drive),
            vec![UbisoftInstall {
                id: "635".to_string(),
                directory: drive
                    .join("Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Far Cry 5"),
                windows_directory:
                    "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games\\Far Cry 5"
                        .to_string(),
            }]
        );
    }

    #[test]
    fn launches_through_the_uplay_protocol() {
        let install = UbisoftInstall {
            id: "635".to_string(),
            directory: PathBuf::from("/games/Far Cry 5"),
            windows_directory: "C:\\games\\Far Cry 5".to_string(),
        };
        let game = game(
            &install,
            "Far Cry 5".to_string(),
            vec!["umu-run".to_string()],
        );
        assert_eq!(game.id, "ubisoft:635");
        assert_eq!(
            game.launch,
            LaunchTarget::Command {
                arguments: vec!["umu-run".to_string(), "uplay://launch/635/0".to_string()],
                working_directory: None,
            }
        );
    }
}
