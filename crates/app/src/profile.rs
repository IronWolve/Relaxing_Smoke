use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use smoke_settings::{CONTROL_NAMES, Quality, Settings};

use crate::placement::Placement;

#[derive(Clone, PartialEq)]
pub(crate) struct Profile {
    pub settings: Settings,
    pub placement: Placement,
    pub fullscreen: bool,
    pub vsync: bool,
    pub enhanced: bool,
    pub quality: Quality,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            placement: Placement::default(),
            fullscreen: false,
            vsync: true,
            enhanced: true,
            quality: Quality::Standard,
        }
    }
}

impl Profile {
    pub(crate) fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                eprintln!("Could not read appearance settings: {error}");
                Self::default()
            }
        }
    }

    fn parse(text: &str) -> Self {
        let mut profile = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match name {
                "fullscreen" => profile.fullscreen = value.parse().unwrap_or(profile.fullscreen),
                "vsync" => profile.vsync = value.parse().unwrap_or(profile.vsync),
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
        let mut text = String::from("# Incense settings\n");
        for name in CONTROL_NAMES {
            if let Some(value) = self.settings.value(name) {
                let _ = writeln!(text, "{name}={value}");
            }
        }
        let _ = writeln!(text, "open-edges={}", u8::from(self.settings.open_edges));
        let _ = writeln!(
            text,
            "fullscreen={}\nvsync={}\nenhanced={}\nquality={}",
            self.fullscreen,
            self.vsync,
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
}

pub(crate) struct Store {
    sender: Option<Sender<Profile>>,
    worker: Option<JoinHandle<()>>,
    latest: Profile,
    dirty_since: Option<Instant>,
}

impl Store {
    pub(crate) fn path() -> io::Result<PathBuf> {
        let binary = env::current_exe()?;
        let folder = binary
            .parent()
            .ok_or_else(|| io::Error::other("The program directory is unavailable"))?;
        Ok(folder.join("data").join("profile.ini"))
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
