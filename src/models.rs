//! The models simplvoice can download, and where they live on disk:
//! ~/.local/share/simplvoice/models/<id>/.

use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// NVIDIA Parakeet through ONNX Runtime, on the CPU.
    Parakeet,
    /// Whisper through whisper.cpp, on the GPU with Vulkan.
    Whisper,
}

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub engine: Engine,
    /// Base URL the files are fetched from.
    pub base_url: &'static str,
    /// File names and sizes in bytes.
    pub files: &'static [(&'static str, u64)],
}

impl Model {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|(_, size)| size).sum()
    }

    pub fn dir(&self) -> PathBuf {
        models_dir().join(self.id)
    }

    pub fn is_downloaded(&self) -> bool {
        self.files
            .iter()
            .all(|(name, _)| self.dir().join(name).is_file())
    }

    /// The path the engine loads: the folder for Parakeet, the file for Whisper.
    pub fn load_path(&self) -> PathBuf {
        match self.engine {
            Engine::Parakeet => self.dir(),
            Engine::Whisper => self.dir().join(self.files[0].0),
        }
    }

    pub fn delete(&self) -> std::io::Result<()> {
        std::fs::remove_dir_all(self.dir())
    }

    /// Downloads every file, calling `progress` with the fraction done. Files
    /// are written as .part and renamed once complete, so an interrupted
    /// download never looks finished.
    pub fn download(&self, mut progress: impl FnMut(f64)) -> anyhow::Result<()> {
        let dir = self.dir();
        std::fs::create_dir_all(&dir)?;
        let total = self.size().max(1) as f64;
        let mut done = 0u64;
        let mut last_report = 0.0;
        for (name, _) in self.files {
            let dest = dir.join(name);
            if dest.is_file() {
                done += std::fs::metadata(&dest)?.len();
                continue;
            }
            let part = dir.join(format!("{name}.part"));
            let url = format!("{}/{}", self.base_url, name);
            let mut response = ureq::get(&url).call()?;
            let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
            let mut file = std::fs::File::create(&part)?;
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n])?;
                done += n as u64;
                let fraction = (done as f64 / total).min(1.0);
                if fraction - last_report >= 0.005 {
                    last_report = fraction;
                    progress(fraction);
                }
            }
            file.sync_all()?;
            std::fs::rename(&part, &dest)?;
        }
        progress(1.0);
        Ok(())
    }
}

pub fn models_dir() -> PathBuf {
    gtk::glib::user_data_dir().join("simplvoice").join("models")
}

pub const DEFAULT_MODEL: &str = "parakeet-tdt-0.6b-v3";

const PARAKEET_V3: &str = "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main";
const WHISPER: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

pub const CATALOG: &[Model] = &[
    Model {
        id: "parakeet-tdt-0.6b-v3",
        name: "Parakeet v3",
        summary: "Fast and accurate, with punctuation. 25 European languages. Runs on the CPU.",
        engine: Engine::Parakeet,
        base_url: PARAKEET_V3,
        files: &[
            ("encoder-model.int8.onnx", 652_183_999),
            ("decoder_joint-model.int8.onnx", 18_202_004),
            ("nemo128.onnx", 139_764),
            ("vocab.txt", 93_939),
        ],
    },
    Model {
        id: "whisper-base.en",
        name: "Whisper base (English)",
        summary: "Small and quick, less accurate. Runs on the GPU.",
        engine: Engine::Whisper,
        base_url: WHISPER,
        files: &[("ggml-base.en.bin", 147_964_211)],
    },
    Model {
        id: "whisper-small.en",
        name: "Whisper small (English)",
        summary: "A good balance of speed and accuracy. Runs on the GPU.",
        engine: Engine::Whisper,
        base_url: WHISPER,
        files: &[("ggml-small.en.bin", 487_614_201)],
    },
    Model {
        id: "whisper-large-v3-turbo",
        name: "Whisper large v3 turbo",
        summary: "Most accurate, 99 languages. Needs a capable GPU.",
        engine: Engine::Whisper,
        base_url: WHISPER,
        files: &[("ggml-large-v3-turbo.bin", 1_624_555_275)],
    },
];

pub fn find(id: &str) -> Option<&'static Model> {
    CATALOG.iter().find(|m| m.id == id)
}

pub fn format_size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else {
        format!("{mb:.0} MB")
    }
}
