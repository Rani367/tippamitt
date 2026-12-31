//! The models this app knows, as data, plus models the person already has on disk.

use crate::EngineKind;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

const BUILT_IN: &str = include_str!("../data/catalogue.json");

#[derive(Debug, thiserror::Error)]
pub enum CatalogueError {
    #[error("the model list cannot be read: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("the model list entry {id} is wrong: {problem}")]
    Invalid { id: String, problem: &'static str },
    #[error("{path} cannot be used: {source}", path = path.display())]
    Unreadable { path: PathBuf, source: io::Error },
    #[error("{path} is not a GGUF model file", path = .0.display())]
    NotGguf(PathBuf),
    #[error("{path} is not a draft model folder with config.json and safetensors weights", path = .0.display())]
    NotDraft(PathBuf),
}

/// Memory class of a Mac, in GB. A Mac uses the largest tier it reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub enum Tier {
    Gb16,
    Gb24,
    Gb32,
    Gb48,
    Gb64,
}

impl From<Tier> for u16 {
    fn from(tier: Tier) -> u16 {
        match tier {
            Tier::Gb16 => 16,
            Tier::Gb24 => 24,
            Tier::Gb32 => 32,
            Tier::Gb48 => 48,
            Tier::Gb64 => 64,
        }
    }
}

impl TryFrom<u16> for Tier {
    type Error = String;
    fn try_from(gb: u16) -> Result<Self, String> {
        Ok(match gb {
            16 => Tier::Gb16,
            24 => Tier::Gb24,
            32 => Tier::Gb32,
            48 => Tier::Gb48,
            64 => Tier::Gb64,
            other => return Err(format!("no {other} GB tier")),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Weights,
    /// Turns images into tokens.
    Projector,
    /// Small model that guesses ahead, for speed. Used by Splash only.
    Draft,
    /// Speech recognition, voice activity or end of turn. Not for an engine.
    Voice,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelFile {
    pub role: Role,
    pub repo: String,
    /// Full commit hash, never a branch.
    pub revision: String,
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

impl ModelFile {
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.path
        )
    }

    /// Models that share a projector or a draft share the file on disk too.
    pub fn local_path(&self, root: &Path) -> PathBuf {
        self.folder(root).join(&self.path)
    }

    fn folder(&self, root: &Path) -> PathBuf {
        root.join(self.repo.replace('/', "__"))
            .join(self.revision.get(..12).unwrap_or(&self.revision))
    }

    fn problem(&self) -> Option<&'static str> {
        let hex = |s: &str, len| {
            s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        };
        let plain = |s: &str| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
        };
        let inside = |s: &str| {
            !s.is_empty()
                && Path::new(s)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
        };
        if !hex(&self.sha256, 64) {
            Some("a SHA-256 is missing or malformed")
        } else if !hex(&self.revision, 40) {
            Some("a revision is not a full commit hash")
        } else if self.repo.split('/').count() != 2 || !plain(&self.repo) || !inside(&self.repo) {
            Some("a repository name is malformed")
        } else if !plain(&self.path) || !inside(&self.path) {
            Some("a file path is malformed")
        } else if self.bytes == 0 {
            Some("a file size is missing")
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub tier: Tier,
    /// The default for its tier.
    pub recommended: bool,
    pub licence: String,
    /// Largest value of the model's coordinates: 999 or 1000.
    pub coordinate_max: u16,
    pub engines: Vec<EngineKind>,
    /// Memory the weights hold while running. Smaller than the download when part stays on disk.
    pub resident_bytes: u64,
    pub note: String,
    pub files: Vec<ModelFile>,
}

impl Model {
    /// The files worth downloading for these engines. Only Splash uses the draft.
    pub fn files_for(&self, engines: &[EngineKind]) -> Vec<&ModelFile> {
        let draft = engines.contains(&EngineKind::Splash);
        self.files
            .iter()
            .filter(|f| draft || f.role != Role::Draft)
            .collect()
    }

    /// Where the files are once downloaded. Does not check that they are there.
    pub fn paths(&self, root: &Path, engines: &[EngineKind]) -> Option<ModelPaths> {
        let files = self.files_for(engines);
        let find = |role| files.iter().find(|f| f.role == role);
        Some(ModelPaths {
            id: self.id.clone(),
            weights: find(Role::Weights)?.local_path(root),
            projector: find(Role::Projector).map(|f| f.local_path(root)),
            draft_dir: find(Role::Draft).map(|f| f.folder(root)),
            coordinate_max: self.coordinate_max,
            engines: self.engines.clone(),
            resident_bytes: self.resident_bytes,
        })
    }

    fn problem(&self) -> Option<&'static str> {
        let weights = self
            .files
            .iter()
            .filter(|f| f.role == Role::Weights)
            .count();
        if weights != 1 {
            Some("it needs exactly one weights file")
        } else if self.engines.is_empty() {
            Some("it names no engine")
        } else if self.licence.is_empty() {
            Some("it names no licence")
        } else if !matches!(self.coordinate_max, 999 | 1000) {
            Some("its coordinate range is not 0-999 or 0-1000")
        } else {
            self.files.iter().find_map(ModelFile::problem)
        }
    }
}

/// How the engines run on Macs of one memory size. Every number that has to be measured is in here and nowhere else.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub tier: Tier,
    /// The longest conversation that both engines hold for sure, reply included. An engine that is asked for more may
    /// refuse, which would end the task.
    pub conversation_tokens: u32,
    pub splash: SplashProfile,
    pub llama: LlamaProfile,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplashProfile {
    /// For example `21G`, or `auto`.
    pub max_memory: String,
    pub context_tokens: u32,
    pub flags: SplashFlags,
}

/// Passed on as they are.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplashFlags {
    pub steady: Vec<String>,
    pub fast: Vec<String>,
}

impl SplashFlags {
    pub fn of(&self, mode: Mode) -> &[String] {
        match mode {
            Mode::Steady => &self.steady,
            Mode::Fast => &self.fast,
        }
    }
}

/// How Splash trades speed for repeatable answers. llama-server has no such choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Of 12 clicks that were asked for again, 1 moved, and 95 of 100 hard references were copied exactly.
    #[default]
    Steady,
    /// 5 of 12 clicks moved, and 86 of 100 references were right.
    Fast,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LlamaProfile {
    pub context_tokens: u32,
    /// Storage of the attention cache, for example `q8_0`.
    pub cache_type: String,
    pub micro_batch: u32,
    pub prompt_cache_mib: u32,
}

impl Profile {
    /// Kept free beside the history: the system prompt with the list of apps, one more full window with the results of a
    /// turn, what the person wants remembered, and the longest reply.
    pub const RESERVED_TOKENS: u32 = 7_800;

    /// The history has to be shortened before it is longer than this.
    pub fn history_tokens(&self) -> usize {
        (self.conversation_tokens - Self::RESERVED_TOKENS) as usize
    }

    fn problem(&self) -> Option<&'static str> {
        // Set by the launch code. A second one would win over it, or expose the engine.
        const OURS: [&str; 9] = [
            "--host",
            "--port",
            "--model",
            "--model-dir",
            "--api-key",
            "--max-memory",
            "--max-context",
            "--max-cache-disk",
            "--persistent-cache",
        ];
        let smallest = self.splash.context_tokens.min(self.llama.context_tokens);
        if self.conversation_tokens < Self::RESERVED_TOKENS + 2_000 {
            Some("its conversation is too short to work with")
        } else if self.conversation_tokens > smallest {
            Some("its conversation is longer than an engine's context")
        } else if [Mode::Steady, Mode::Fast]
            .iter()
            .flat_map(|m| self.splash.flags.of(*m))
            .any(|f| OURS.contains(&f.as_str()))
        {
            Some("it sets a flag that the launch code sets")
        } else {
            None
        }
    }
}

/// A model for speech. The app works without them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceModel {
    pub id: String,
    pub name: String,
    pub licence: String,
    /// Small enough to come with the app.
    pub bundled: bool,
    pub resident_bytes: u64,
    pub note: String,
    pub file: ModelFile,
    /// What else it needs, in the same folder.
    #[serde(default)]
    pub more: Vec<ModelFile>,
}

impl VoiceModel {
    /// Everything to download.
    pub fn files(&self) -> Vec<&ModelFile> {
        std::iter::once(&self.file).chain(&self.more).collect()
    }

    pub fn bytes(&self) -> u64 {
        self.files().iter().map(|f| f.bytes).sum()
    }

    fn problem(&self) -> Option<&'static str> {
        let files = self.files();
        let is_apart =
            |f: &&ModelFile| (&f.repo, &f.revision) != (&self.file.repo, &self.file.revision);
        if files.iter().any(|f| f.role != Role::Voice) {
            Some("it is not a voice file")
        } else if files.iter().any(is_apart) {
            Some("its files would not be in one folder")
        } else {
            files.into_iter().find_map(ModelFile::problem)
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    /// Day the hashes were last compared with the Hugging Face API.
    pub checked: String,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    pub models: Vec<Model>,
    #[serde(default)]
    pub voice: Vec<VoiceModel>,
}

impl Catalogue {
    pub fn built_in() -> Result<Self, CatalogueError> {
        Self::parse(BUILT_IN)
    }

    pub fn parse(json: &str) -> Result<Self, CatalogueError> {
        let catalogue: Self = serde_json::from_str(json)?;
        let wrong = |id: &str, problem| {
            Err(CatalogueError::Invalid {
                id: id.to_owned(),
                problem,
            })
        };
        let (mut ids, mut defaults, mut tiers) = (HashSet::new(), HashSet::new(), HashSet::new());
        for profile in &catalogue.profiles {
            let twice = (!tiers.insert(profile.tier)).then_some("its tier has two profiles");
            if let Some(problem) = twice.or_else(|| profile.problem()) {
                return wrong(&profile.name, problem);
            }
        }
        for model in &catalogue.models {
            let problem = if !ids.insert(&model.id) {
                Some("its id is used twice")
            } else if model.recommended && !defaults.insert(model.tier) {
                Some("its tier has two recommended models")
            } else {
                model.problem()
            };
            if let Some(problem) = problem {
                return wrong(&model.id, problem);
            }
        }
        for voice in &catalogue.voice {
            let problem = if !ids.insert(&voice.id) {
                Some("its id is used twice")
            } else {
                voice.problem()
            };
            if let Some(problem) = problem {
                return wrong(&voice.id, problem);
            }
        }
        Ok(catalogue)
    }

    pub fn get(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn voice(&self, id: &str) -> Option<&VoiceModel> {
        self.voice.iter().find(|v| v.id == id)
    }

    /// The model whose weights this file seems to be, by name and size. Its content is not checked here.
    pub fn recognise(&self, weights: &Path) -> Option<&Model> {
        let bytes = weights.metadata().ok()?.len();
        self.models.iter().find(|m| {
            m.files.iter().any(|f| {
                f.role == Role::Weights
                    && f.bytes == bytes
                    && Path::new(&f.path).file_name() == weights.file_name()
            })
        })
    }

    /// The profile for the largest tier up to this one. A Mac below every tier gets the smallest profile.
    pub fn profile(&self, tier: Option<Tier>) -> Option<&Profile> {
        let reached = |p: &&Profile| tier.is_some_and(|t| p.tier <= t);
        self.profiles
            .iter()
            .filter(reached)
            .max_by_key(|p| p.tier)
            .or_else(|| self.profiles.iter().min_by_key(|p| p.tier))
    }

    pub fn recommended(&self, tier: Tier) -> Option<&Model> {
        self.models.iter().find(|m| m.tier == tier && m.recommended)
    }
}

/// Everything an engine needs to load one model. Safe to keep in settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPaths {
    pub id: String,
    pub weights: PathBuf,
    pub projector: Option<PathBuf>,
    pub draft_dir: Option<PathBuf>,
    pub coordinate_max: u16,
    pub engines: Vec<EngineKind>,
    pub resident_bytes: u64,
}

impl ModelPaths {
    /// Use a model that is already on this Mac. The person vouches for it, so there is no hash to check,
    /// only that each file is what it claims to be. Without a projector the model cannot see.
    pub fn local(
        weights: &Path,
        projector: Option<&Path>,
        draft_dir: Option<&Path>,
        coordinate_max: u16,
    ) -> Result<Self, CatalogueError> {
        let mut resident_bytes = check_gguf(weights)?;
        if let Some(projector) = projector {
            resident_bytes += check_gguf(projector)?;
        }
        if let Some(dir) = draft_dir {
            resident_bytes += check_draft(dir)?;
        }
        let name = weights
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Self {
            id: format!("local/{name}"),
            weights: absolute(weights)?,
            projector: projector.map(absolute).transpose()?,
            draft_dir: draft_dir.map(absolute).transpose()?,
            coordinate_max,
            engines: vec![EngineKind::Splash, EngineKind::Llama],
            resident_bytes,
        })
    }
}

fn unreadable(path: &Path) -> impl FnOnce(io::Error) -> CatalogueError {
    let path = path.to_path_buf();
    move |source| CatalogueError::Unreadable { path, source }
}

fn absolute(path: &Path) -> Result<PathBuf, CatalogueError> {
    path.canonicalize().map_err(unreadable(path))
}

fn check_gguf(path: &Path) -> Result<u64, CatalogueError> {
    let mut file = File::open(path).map_err(unreadable(path))?;
    let mut magic = [0; 4];
    match file.read_exact(&mut magic) {
        Ok(()) if &magic == b"GGUF" => Ok(file.metadata().map_err(unreadable(path))?.len()),
        Ok(()) => Err(CatalogueError::NotGguf(path.into())),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
            Err(CatalogueError::NotGguf(path.into()))
        }
        Err(e) => Err(unreadable(path)(e)),
    }
}

fn check_draft(dir: &Path) -> Result<u64, CatalogueError> {
    let mut bytes = 0;
    for entry in dir.read_dir().map_err(unreadable(dir))? {
        let path = entry.map_err(unreadable(dir))?.path();
        if path.extension().is_some_and(|e| e == "safetensors") {
            bytes += path.metadata().map_err(unreadable(&path))?.len();
        }
    }
    if bytes == 0 || !dir.join("config.json").is_file() {
        return Err(CatalogueError::NotDraft(dir.into()));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_list_is_valid_and_covers_every_tier() {
        let c = Catalogue::built_in().unwrap();
        for tier in [Tier::Gb16, Tier::Gb24, Tier::Gb32, Tier::Gb48, Tier::Gb64] {
            let model = c
                .recommended(tier)
                .unwrap_or_else(|| panic!("no model for {tier:?}"));
            assert!(
                model.files.iter().any(|f| f.role == Role::Projector),
                "{} cannot see",
                model.id
            );
            assert_eq!(c.profile(Some(tier)).unwrap().tier, tier);
        }
        assert_eq!(c.profile(None).unwrap().tier, Tier::Gb16);
        for model in &c.models {
            // Splash refuses a local model without a draft unless its own cache happens to hold one.
            assert_eq!(
                model.engines.contains(&EngineKind::Splash),
                model.files.iter().any(|f| f.role == Role::Draft),
                "{}",
                model.id
            );
        }
    }

    #[test]
    fn unpinned_or_escaping_entries_are_refused() {
        let good = BUILT_IN;
        let sha = "9401e13f77ffdf4c1c27f1a4df76f8b4864b9c85c23b8cebcd6ba91ebfc00391";
        for (from, to) in [
            (sha, "unknown"),
            ("c851f85043b1b617f42638578c31ad9e7c210896", "main"),
            ("Agent-Venus-35BA3B-IQ3_XXS.gguf", "../../escape.gguf"),
            ("Agent-Venus-35BA3B-IQ3_XXS.gguf", "/etc/x.gguf"),
            ("Agent-Venus-35BA3B-IQ3_XXS.gguf", "x.gguf?download=1"),
            (
                "\"id\": \"agent-venus-35b-iq3-xxs\"",
                "\"id\": \"agent-venus-35b-iq2-m\"",
            ),
        ] {
            assert!(good.contains(from));
            assert!(
                matches!(
                    Catalogue::parse(&good.replace(from, to)),
                    Err(CatalogueError::Invalid { .. })
                ),
                "{to}"
            );
        }
    }

    #[test]
    fn the_model_for_32_gb_is_holo4_and_the_other_choice_is_smaller() {
        let c = Catalogue::built_in().unwrap();
        let tier: Vec<_> = c.models.iter().filter(|m| m.tier == Tier::Gb32).collect();
        assert_eq!(tier[0].id, "holo4-35b-iq3-m");
        assert_eq!(tier[1].id, "agent-venus-35b-iq3-xxs");
        assert!(tier[0].recommended && !tier[1].recommended && tier.len() == 2);
        assert!(tier[1].resident_bytes < tier[0].resident_bytes);
    }

    #[test]
    fn a_profile_leaves_room_for_the_rest_of_the_prompt() {
        for profile in Catalogue::built_in().unwrap().profiles {
            let whole = profile.history_tokens() + Profile::RESERVED_TOKENS as usize;
            assert!(whole <= profile.splash.context_tokens as usize);
            assert!(whole <= profile.llama.context_tokens as usize);
            assert!(profile.history_tokens() >= 2_000, "{}", profile.name);
        }
    }

    /// Splash held a prompt of 22,785 tokens in 21 GB in both modes, and only 8,368 with its attention cache at bf16.
    #[test]
    fn on_32_gb_the_history_is_folded_well_before_the_measured_limit() {
        let c = Catalogue::built_in().unwrap();
        let profile = c.profile(Some(Tier::Gb32)).unwrap();
        let splash = &profile.splash;
        assert_eq!(
            (splash.max_memory.as_str(), splash.context_tokens),
            ("22016M", 32_768)
        );
        assert!(profile.conversation_tokens <= 20_000);
    }

    #[test]
    fn steady_is_the_default_and_leaves_the_attention_cache_small() {
        assert_eq!(Mode::default(), Mode::Steady);
        for profile in Catalogue::built_in().unwrap().profiles {
            let flags = &profile.splash.flags;
            // Where memory is short, the state of the conversation is rounded, or it is lost between two steps.
            let state = if profile.tier == Tier::Gb24 {
                " --state-format bf16"
            } else {
                ""
            };
            assert_eq!(
                flags.of(Mode::Steady).join(" "),
                format!("--verify-rows all --activations bf16 --cached-states exact{state}")
            );
            assert!(flags.of(Mode::Fast).is_empty());
        }
    }

    #[test]
    fn a_profile_cannot_undo_what_keeps_the_engine_private() {
        let changed = |from: &str, to: &str| {
            let text = BUILT_IN.replacen(from, to, 1);
            assert_ne!(text, BUILT_IN);
            Catalogue::parse(&text)
        };
        for (from, to) in [
            ("\"--verify-rows\"", "\"--host\""),
            ("\"--verify-rows\"", "\"--persistent-cache\""),
            (
                "\"conversation_tokens\": 12000",
                "\"conversation_tokens\": 7000",
            ),
            (
                "\"conversation_tokens\": 12000",
                "\"conversation_tokens\": 40000",
            ),
            ("\"tier\": 24", "\"tier\": 16"),
            ("\"role\": \"voice\"", "\"role\": \"weights\""),
            // The first of the files that belong together.
            (
                "\"repo\": \"gradium/phonon-31m-en\"",
                "\"repo\": \"gradium/other\"",
            ),
        ] {
            assert!(
                matches!(changed(from, to), Err(CatalogueError::Invalid { .. })),
                "{to}"
            );
        }
    }

    #[test]
    fn a_voice_with_several_files_keeps_them_together() {
        let c = Catalogue::built_in().unwrap();
        let voice = c.voice("phonon-31m-en").unwrap();
        assert_eq!((voice.files().len(), voice.bytes()), (4, 65_051_089));
        let root = Path::new("/models");
        let folder = voice.file.local_path(root);
        for file in voice.files() {
            assert_eq!(file.local_path(root).parent(), folder.parent());
        }
        assert_eq!(c.voice("silero-vad-v6.2").unwrap().files().len(), 1);
    }

    #[test]
    fn draft_is_skipped_when_only_llama_can_run() {
        let c = Catalogue::built_in().unwrap();
        let model = c.recommended(Tier::Gb32).unwrap();
        let root = Path::new("/models");
        assert!(
            model
                .paths(root, &[EngineKind::Llama])
                .unwrap()
                .draft_dir
                .is_none()
        );
        let both = model
            .paths(root, &[EngineKind::Splash, EngineKind::Llama])
            .unwrap();
        assert!(both.draft_dir.unwrap().starts_with(root));
    }

    #[test]
    fn local_models_are_checked_by_content_not_name() {
        let dir = tempfile::tempdir().unwrap();
        let (good, fake) = (dir.path().join("mine.gguf"), dir.path().join("fake.gguf"));
        std::fs::write(&good, b"GGUF\x03\0\0\0").unwrap();
        std::fs::write(&fake, b"<ht").unwrap();
        let paths = ModelPaths::local(&good, None, None, 1000).unwrap();
        assert_eq!(paths.id, "local/mine");
        assert!(paths.weights.is_absolute());
        assert!(matches!(
            ModelPaths::local(&fake, None, None, 1000),
            Err(CatalogueError::NotGguf(_))
        ));
        assert!(matches!(
            ModelPaths::local(&good, Some(&fake), None, 1000),
            Err(CatalogueError::NotGguf(_))
        ));
        assert!(matches!(
            ModelPaths::local(&good, None, Some(dir.path()), 1000),
            Err(CatalogueError::NotDraft(_))
        ));
        assert!(matches!(
            ModelPaths::local(&dir.path().join("none"), None, None, 1000),
            Err(CatalogueError::Unreadable { .. })
        ));
    }
}
