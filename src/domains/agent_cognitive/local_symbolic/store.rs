use super::cases::verify_package_cases;
use super::store_fs::{
    ensure_inside_root, io_message, package_fingerprint, parse_package, read_bounded,
    valid_fingerprint, valid_id, write_new_file,
};
use super::{KnowledgePackage, KnowledgeRegistry, built_in_packages};
use crate::config::app_paths::AppPaths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

const MANIFEST_SCHEMA_VERSION: u16 = 1;
const MAX_ACTIVE_PACKAGES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeCandidateInfo {
    pub package_id: String,
    pub version: Option<String>,
    pub fingerprint: String,
    pub active: bool,
    pub valid: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeInventory {
    pub active_fingerprint: String,
    pub candidates: Vec<KnowledgeCandidateInfo>,
}

#[derive(Debug, Clone)]
pub struct LoadedKnowledge {
    pub registry: KnowledgeRegistry,
    pub warning: Option<String>,
}

#[derive(Debug, Clone)]
pub struct KnowledgeStore {
    root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActiveManifest {
    schema_version: u16,
    packages: Vec<ActivePackage>,
    combined_fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivePackage {
    package_id: String,
    fingerprint: String,
}

impl KnowledgeStore {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        Self::new(paths.data_path(&["knowledge"]))
    }

    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    pub fn validate_file(&self, file: &Path) -> Result<(String, String, String), String> {
        let bytes = read_bounded(file)?;
        let package = parse_package(&bytes)?;
        let (registry, _packages) = self.registry_with_candidate(&package)?;
        verify_package_cases(&registry, &package).map_err(str::to_string)?;
        let fingerprint = package_fingerprint(&package)?;
        Ok((package.package_id, package.version, fingerprint))
    }

    pub fn stage_file(&self, file: &Path) -> Result<KnowledgeCandidateInfo, String> {
        let bytes = read_bounded(file)?;
        let package = parse_package(&bytes)?;
        let (registry, _) = self.registry_with_candidate(&package)?;
        verify_package_cases(&registry, &package).map_err(str::to_string)?;
        let fingerprint = package_fingerprint(&package)?;
        let canonical = serde_json::to_vec_pretty(&package)
            .map_err(|_| "knowledge_package_invalid".to_string())?;
        let path = self.candidate_path(&package.package_id, &fingerprint);
        self.write_immutable(&path, &canonical)?;
        Ok(KnowledgeCandidateInfo {
            package_id: package.package_id,
            version: Some(package.version),
            fingerprint,
            active: false,
            valid: true,
            error: None,
        })
    }

    pub fn inventory(&self) -> Result<KnowledgeInventory, String> {
        let manifest = self.read_manifest()?;
        let active_fingerprint = if let Some(manifest) = &manifest {
            manifest.combined_fingerprint.clone()
        } else {
            KnowledgeRegistry::load(built_in_packages().map_err(str::to_string)?)?
                .fingerprint()
                .to_string()
        };
        let active: HashMap<_, _> = manifest
            .as_ref()
            .into_iter()
            .flat_map(|manifest| &manifest.packages)
            .map(|package| (package.package_id.as_str(), package.fingerprint.as_str()))
            .collect();
        let mut candidates = Vec::new();
        let candidates_root = self.candidates_root();
        if candidates_root.exists() {
            ensure_inside_root(&self.root, &candidates_root)?;
            for package_dir in fs::read_dir(&candidates_root).map_err(io_message)? {
                let package_dir = package_dir.map_err(io_message)?;
                if !package_dir.file_type().map_err(io_message)?.is_dir() {
                    continue;
                }
                let package_id = package_dir.file_name().to_string_lossy().into_owned();
                for entry in fs::read_dir(package_dir.path()).map_err(io_message)? {
                    let entry = entry.map_err(io_message)?;
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                        continue;
                    }
                    let fingerprint = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or_default()
                        .to_string();
                    ensure_inside_root(&self.root, &path)?;
                    let parsed = read_bounded(&path)
                        .and_then(|bytes| parse_package(&bytes))
                        .and_then(|package| {
                            let actual = package_fingerprint(&package)?;
                            if package.package_id != package_id || actual != fingerprint {
                                return Err("knowledge_candidate_identity_mismatch".into());
                            }
                            Ok(package)
                        });
                    match parsed {
                        Ok(package) => candidates.push(KnowledgeCandidateInfo {
                            package_id: package.package_id.clone(),
                            version: Some(package.version),
                            fingerprint: fingerprint.clone(),
                            active: active.get(package_id.as_str()) == Some(&fingerprint.as_str()),
                            valid: true,
                            error: None,
                        }),
                        Err(error) => candidates.push(KnowledgeCandidateInfo {
                            package_id: package_id.clone(),
                            version: None,
                            fingerprint,
                            active: false,
                            valid: false,
                            error: Some(error),
                        }),
                    }
                }
            }
        }
        candidates.sort_by(|a, b| {
            a.package_id
                .cmp(&b.package_id)
                .then_with(|| a.fingerprint.cmp(&b.fingerprint))
        });
        Ok(KnowledgeInventory {
            active_fingerprint,
            candidates,
        })
    }

    pub fn activate(
        &self,
        package_id: &str,
        requested_fingerprint: Option<&str>,
    ) -> Result<String, String> {
        let _lock = self.acquire_activation_lock()?;
        let selected = self.select_candidate(package_id, requested_fingerprint)?;
        let mut packages = self.load_active_packages()?;
        let mut candidate_closure = Vec::new();
        self.collect_candidate_closure(&selected, &mut candidate_closure, &mut HashMap::new())?;
        let mut merged: HashMap<String, KnowledgePackage> = packages
            .drain(..)
            .map(|package| (package.package_id.clone(), package))
            .collect();
        for package in candidate_closure {
            merged.insert(package.package_id.clone(), package);
        }
        let active_packages: Vec<_> = merged.into_values().collect();
        if active_packages.len() > MAX_ACTIVE_PACKAGES {
            return Err("knowledge_active_package_limit".into());
        }
        let (registry, packages) = self.registry_with_candidates(&active_packages)?;
        for package in &packages {
            verify_package_cases(&registry, package).map_err(str::to_string)?;
        }
        let manifest = ActiveManifest {
            schema_version: MANIFEST_SCHEMA_VERSION,
            packages: packages
                .iter()
                .map(|package| {
                    Ok(ActivePackage {
                        package_id: package.package_id.clone(),
                        fingerprint: package_fingerprint(package)?,
                    })
                })
                .collect::<Result<_, String>>()?,
            combined_fingerprint: registry.fingerprint().to_string(),
        };
        let bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|_| "knowledge_manifest_invalid".to_string())?;
        self.write_atomic(&self.manifest_path(), &bytes)?;
        Ok(manifest.combined_fingerprint)
    }

    pub fn load_active(&self) -> LoadedKnowledge {
        match self.load_active_registry() {
            Ok(registry) => LoadedKnowledge {
                registry,
                warning: None,
            },
            Err(error) => LoadedKnowledge {
                registry: KnowledgeRegistry::load(
                    built_in_packages().expect("compiled built-in packages are valid"),
                )
                .expect("compiled built-in packages validate"),
                warning: Some(format!("active_knowledge_unavailable:{error}")),
            },
        }
    }

    fn load_active_registry(&self) -> Result<KnowledgeRegistry, String> {
        let Some(manifest) = self.read_manifest()? else {
            return KnowledgeRegistry::load(built_in_packages().map_err(str::to_string)?)
                .map_err(str::to_string);
        };
        let mut packages = Vec::new();
        for active in &manifest.packages {
            let package = self.read_candidate(&active.package_id, &active.fingerprint)?;
            packages.push(package);
        }
        let (registry, _) = self.registry_with_candidates(&packages)?;
        if registry.fingerprint() != manifest.combined_fingerprint {
            return Err("knowledge_manifest_fingerprint_mismatch".into());
        }
        Ok(registry)
    }

    fn load_active_packages(&self) -> Result<Vec<KnowledgePackage>, String> {
        let Some(manifest) = self.read_manifest()? else {
            return Ok(Vec::new());
        };
        manifest
            .packages
            .iter()
            .map(|entry| self.read_candidate(&entry.package_id, &entry.fingerprint))
            .collect()
    }

    fn read_manifest(&self) -> Result<Option<ActiveManifest>, String> {
        let path = self.manifest_path();
        if !path.exists() {
            return Ok(None);
        }
        ensure_inside_root(&self.root, &path)?;
        let bytes = read_bounded(&path)?;
        let manifest: ActiveManifest =
            serde_json::from_slice(&bytes).map_err(|_| "knowledge_manifest_invalid".to_string())?;
        if manifest.schema_version != MANIFEST_SCHEMA_VERSION
            || manifest.packages.len() > MAX_ACTIVE_PACKAGES
            || !valid_fingerprint(&manifest.combined_fingerprint)
        {
            return Err("knowledge_manifest_invalid".into());
        }
        Ok(Some(manifest))
    }

    fn select_candidate(
        &self,
        package_id: &str,
        requested_fingerprint: Option<&str>,
    ) -> Result<KnowledgePackage, String> {
        if !valid_id(package_id) {
            return Err("knowledge_package_id_invalid".into());
        }
        if let Some(fingerprint) = requested_fingerprint {
            if !valid_fingerprint(fingerprint) {
                return Err("knowledge_fingerprint_invalid".into());
            }
            return self.read_candidate(package_id, fingerprint);
        }
        let directory = self.candidates_root().join(package_id);
        let mut matches = Vec::new();
        if directory.exists() {
            for entry in fs::read_dir(directory).map_err(io_message)? {
                let entry = entry.map_err(io_message)?;
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                    let fingerprint = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or_default();
                    if let Ok(package) = self.read_candidate(package_id, fingerprint) {
                        matches.push(package);
                    }
                }
            }
        }
        match matches.as_slice() {
            [package] => Ok(package.clone()),
            [] => Err("knowledge_candidate_missing".into()),
            _ => Err("knowledge_candidate_ambiguous_use_fingerprint".into()),
        }
    }

    fn registry_with_candidate(
        &self,
        candidate: &KnowledgePackage,
    ) -> Result<(KnowledgeRegistry, Vec<KnowledgePackage>), String> {
        self.registry_with_candidates(std::slice::from_ref(candidate))
    }

    fn registry_with_candidates(
        &self,
        roots: &[KnowledgePackage],
    ) -> Result<(KnowledgeRegistry, Vec<KnowledgePackage>), String> {
        let mut packages = Vec::new();
        let mut collected = HashMap::new();
        for root in roots {
            self.collect_candidate_closure(root, &mut packages, &mut collected)?;
        }
        let mut all = built_in_packages().map_err(str::to_string)?;
        all.extend(packages.clone());
        let registry = KnowledgeRegistry::load(all).map_err(str::to_string)?;
        Ok((registry, packages))
    }

    fn collect_candidate_closure(
        &self,
        package: &KnowledgePackage,
        output: &mut Vec<KnowledgePackage>,
        collected: &mut HashMap<String, String>,
    ) -> Result<(), String> {
        let fingerprint = package_fingerprint(package)?;
        let builtins = built_in_packages().map_err(str::to_string)?;
        if let Some(builtin) = builtins
            .iter()
            .find(|item| item.package_id == package.package_id)
        {
            return if package_fingerprint(builtin)? == fingerprint {
                Ok(())
            } else {
                Err("knowledge_builtin_package_immutable".into())
            };
        }
        if let Some(existing) = collected.get(&package.package_id) {
            return if existing == &fingerprint {
                Ok(())
            } else {
                Err("knowledge_dependency_version_conflict".into())
            };
        }
        collected.insert(package.package_id.clone(), fingerprint.clone());
        output.push(package.clone());
        for dependency in &package.dependencies {
            if let Some(builtin) = builtins
                .iter()
                .find(|item| item.package_id == dependency.package_id)
            {
                if package_fingerprint(builtin)? != dependency.fingerprint {
                    return Err("knowledge_dependency_fingerprint_invalid".into());
                }
                continue;
            }
            if collected.get(&dependency.package_id) == Some(&dependency.fingerprint) {
                continue;
            }
            let dependency_package =
                self.read_candidate(&dependency.package_id, &dependency.fingerprint)?;
            self.collect_candidate_closure(&dependency_package, output, collected)?;
        }
        Ok(())
    }

    fn read_candidate(
        &self,
        package_id: &str,
        fingerprint: &str,
    ) -> Result<KnowledgePackage, String> {
        if !valid_id(package_id) || !valid_fingerprint(fingerprint) {
            return Err("knowledge_candidate_identity_invalid".into());
        }
        let path = self.candidate_path(package_id, fingerprint);
        ensure_inside_root(&self.root, &path)?;
        let bytes = read_bounded(&path)?;
        let package = parse_package(&bytes)?;
        if package.package_id != package_id || package_fingerprint(&package)? != fingerprint {
            return Err("knowledge_candidate_identity_mismatch".into());
        }
        Ok(package)
    }

    fn write_immutable(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let parent = path.parent().ok_or("knowledge_candidate_path_invalid")?;
        fs::create_dir_all(parent).map_err(io_message)?;
        ensure_inside_root(&self.root, parent)?;
        if path.exists() {
            ensure_inside_root(&self.root, path)?;
            return if read_bounded(path)? == bytes {
                Ok(())
            } else {
                Err("knowledge_candidate_immutable_conflict".into())
            };
        }
        write_new_file(path, bytes)
    }

    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let parent = path.parent().ok_or("knowledge_manifest_path_invalid")?;
        fs::create_dir_all(parent).map_err(io_message)?;
        ensure_inside_root(&self.root, parent)?;
        let temporary = parent.join(format!(".active-{}.tmp", uuid::Uuid::new_v4()));
        write_new_file(&temporary, bytes)?;
        match fs::rename(&temporary, path) {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = fs::remove_file(&temporary);
                Err(io_message(error))
            }
        }
    }

    fn acquire_activation_lock(&self) -> Result<ActivationLock, String> {
        fs::create_dir_all(&self.root).map_err(io_message)?;
        let path = self.root.join(".activation.lock");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    "knowledge_activation_locked".to_string()
                } else {
                    io_message(error)
                }
            })?;
        Ok(ActivationLock { path })
    }

    fn candidates_root(&self) -> PathBuf {
        self.root.join("candidates")
    }

    fn manifest_path(&self) -> PathBuf {
        self.root.join("active.json")
    }

    fn candidate_path(&self, package_id: &str, fingerprint: &str) -> PathBuf {
        self.candidates_root()
            .join(package_id)
            .join(format!("{fingerprint}.json"))
    }
}

struct ActivationLock {
    path: PathBuf,
}

impl Drop for ActivationLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
