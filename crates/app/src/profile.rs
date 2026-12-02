use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use smoke_settings::{CONTROL_NAMES, PRESETS, PRESETS_3D, Quality, Settings};

use crate::placement::Placement;

#[derive(Clone, PartialEq)]
pub(crate) struct Profile {
    pub settings: Settings,
    pub placement: Placement,
    pub fullscreen: bool,
    pub vsync: bool,
    pub volumetric: bool,
    pub enhanced: bool,
    pub quality: Quality,
}

impl Default for Profile {
    fn default() -> Self {
        Self::default_for(false)
    }
}

impl Profile {
    pub(crate) fn default_for(volumetric: bool) -> Self {
        Self {
            settings: default_settings(volumetric),
            placement: Placement::default(),
            fullscreen: false,
            vsync: true,
            volumetric,
            enhanced: true,
            quality: Quality::Standard,
        }
    }

    pub(crate) fn load(path: &Path, default_volumetric: bool) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text, default_volumetric),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Self::default_for(default_volumetric)
            }
            Err(error) => {
                eprintln!("Could not read appearance settings: {error}");
                Self::default_for(default_volumetric)
            }
        }
    }

    fn parse(text: &str, default_volumetric: bool) -> Self {
        let mut profile = Self::default_for(default_volumetric);
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match name {
                "fullscreen" => profile.fullscreen = value.parse().unwrap_or(profile.fullscreen),
                "vsync" => profile.vsync = value.parse().unwrap_or(profile.vsync),
                "volumetric" => profile.volumetric = value.parse().unwrap_or(profile.volumetric),
                "enhanced" => profile.enhanced = value.parse().unwrap_or(profile.enhanced),
                "quality" => profile.quality = Quality::parse(value).unwrap_or(profile.quality),
                _ if profile.placement.read(name, value) => (),
                _ => {
                    let _ = profile.settings.apply_override(name, value);
                }
            }
        }
        profile
    }

    fn serialize(&self) -> String {
        let mut text = String::from("# Relaxing_Smoke settings\n");
        for name in CONTROL_NAMES {
            if let Some(value) = self.settings.value(name) {
                let _ = writeln!(text, "{name}={value}");
            }
        }
        let _ = writeln!(text, "open-edges={}", u8::from(self.settings.open_edges));
        let _ = writeln!(
            text,
            "fullscreen={}\nvsync={}\nvolumetric={}\nenhanced={}\nquality={}",
            self.fullscreen,
            self.vsync,
            self.volumetric,
            self.enhanced,
            self.quality.label().to_ascii_lowercase()
        );
        self.placement.write(&mut text);
        text
    }

    pub(crate) fn record_controls(&mut self, before: Settings, after: Settings) {
        if before == after {
            return;
        }
        for name in CONTROL_NAMES {
            if let Some(new) = after.value(name)
                && before.value(name) != Some(new)
            {
                let _ = self.settings.apply_override(name, &new.to_string());
            }
        }
        if before.open_edges != after.open_edges {
            self.settings.open_edges = after.open_edges;
        }
    }

    pub(crate) fn reset_defaults(
        &mut self,
        default_volumetric: bool,
        settings: &mut Settings,
        options: &mut smoke_settings::SimulationOptions,
        vsync: &mut bool,
    ) {
        *settings = default_settings(default_volumetric);
        self.settings = *settings;
        *vsync = true;
        self.vsync = true;
        options.volumetric = default_volumetric;
        options.enhanced = true;
        options.quality = Quality::Standard;
        options.black_background = false;
        self.volumetric = default_volumetric;
        self.enhanced = true;
        self.quality = Quality::Standard;
    }
}

pub(crate) struct Store {
    sender: Option<Sender<Profile>>,
    worker: Option<JoinHandle<()>>,
    latest: Profile,
    dirty_since: Option<Instant>,
}

pub(crate) fn default_settings(volumetric: bool) -> Settings {
    if volumetric {
        PRESETS_3D[0].settings
    } else {
        Settings::default()
    }
}

pub(crate) fn adapt_preset_on_mode_switch(settings: &mut Settings, volumetric: bool) {
    if volumetric && PRESETS.iter().any(|p| p.settings == *settings) {
        *settings = PRESETS_3D[0].settings;
    } else if !volumetric && PRESETS_3D.iter().any(|p| p.settings == *settings) {
        *settings = PRESETS[0].settings;
    }
}

impl Store {
    pub(crate) fn path(volumetric_binary: bool) -> io::Result<PathBuf> {
        let file = if volumetric_binary {
            "profile-3d.ini"
        } else {
            "profile.ini"
        };
        Ok(program_data_dir()?.join(file))
    }

    pub(crate) fn new(path: PathBuf, initial: Profile) -> io::Result<Self> {
        let (sender, queue) = mpsc::channel::<Profile>();
        let worker = thread::Builder::new()
            .name("appearance-save".into())
            .spawn(move || {
                while let Ok(next) = queue.recv() {
                    let latest = queue.try_iter().last().unwrap_or(next);
                    if let Err(error) = write_atomic(&path, &latest.serialize()) {
                        eprintln!("Could not save appearance settings: {error}");
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
            latest: initial,
            dirty_since: None,
        })
    }

    pub(crate) fn update(&mut self, profile: &Profile, now: Instant) {
        if self.latest != *profile {
            self.latest.clone_from(profile);
            self.dirty_since = Some(now);
        }
        if self
            .dirty_since
            .is_some_and(|changed| now.duration_since(changed) >= Duration::from_millis(400))
        {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.dirty_since.take().is_some()
            && let Some(sender) = &self.sender
        {
            let _ = sender.send(self.latest.clone());
        }
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.flush();
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn program_data_dir() -> io::Result<PathBuf> {
    let anchor = env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or(env::current_exe()?);
    let mut folder = anchor
        .parent()
        .ok_or_else(|| io::Error::other("The program directory is unavailable"))?;
    if folder.ends_with("Contents/MacOS")
        && let Some(bundle_parent) = folder.parent().and_then(Path::parent).and_then(Path::parent)
    {
        folder = bundle_parent;
    }
    if is_system_location(folder)
        && let Some(user_dir) = fallback_data_dir()
    {
        return Ok(user_dir);
    }
    Ok(folder.join("data"))
}

fn is_system_location(folder: &Path) -> bool {
    folder == Path::new("/Applications")
        || folder.starts_with("/private/var/folders")
        || folder.starts_with("/usr/")
        || folder == Path::new("/bin")
        || folder == Path::new("/opt")
}

fn fallback_data_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let home = PathBuf::from(env::var_os("HOME")?);
        return Some(home.join("Library/Application Support/Relaxing_Smoke/data"));
    }
    if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("relaxing-smoke/data"));
    }
    let home = PathBuf::from(env::var_os("HOME")?);
    Some(home.join(".local/share/relaxing-smoke/data"))
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let pending = path.with_extension(format!("{}.new", std::process::id()));
    let mut file = fs::File::create(&pending)?;
    let write_res = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = write_res.and_then(|()| {
        fs::rename(&pending, path).or_else(|_| {
            thread::sleep(Duration::from_millis(15));
            fs::rename(&pending, path)
        })
    });
    if result.is_err() {
        let _ = fs::remove_file(&pending);
    }
    result
}
