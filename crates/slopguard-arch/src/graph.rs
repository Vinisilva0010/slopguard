use serde::Serialize;
use slopguard_core::Config;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct DependencyEdge {
    pub from: String,
    pub to: String,
    pub forbidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DependencyGraph {
    pub project: String,
    pub nodes: Vec<String>,
    pub edges: Vec<DependencyEdge>,
}

#[must_use]
pub fn build_dependency_graph(root: &Path, config: &Config) -> DependencyGraph {
    let crates_dir = root.join("crates");
    if crates_dir.is_dir() {
        return build_rust_workspace_graph(root, &crates_dir, config);
    }

    let src_dir = root.join("src");
    if src_dir.is_dir() {
        return build_src_layer_graph(root, &src_dir, config);
    }

    DependencyGraph {
        project: config.project.name.clone(),
        nodes: Vec::new(),
        edges: Vec::new(),
    }
}

fn build_rust_workspace_graph(
    root: &Path,
    crates_dir: &Path,
    config: &Config,
) -> DependencyGraph {
    let mut crate_paths: BTreeMap<String, String> = BTreeMap::new();
    let mut crate_tomls: BTreeMap<String, String> = BTreeMap::new();

    if let Ok(entries) = fs::read_dir(crates_dir) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest = dir.join("Cargo.toml");
            let Ok(content) = fs::read_to_string(&manifest) else {
                continue;
            };
            let crate_name = parse_cargo_package_name(&content).unwrap_or_else(|| {
                entry.file_name().to_string_lossy().into_owned()
            });
            let rel_dir = dir
                .strip_prefix(root)
                .unwrap_or(&dir)
                .to_string_lossy()
                .replace('\\', "/");
            crate_paths.insert(crate_name.clone(), rel_dir);
            crate_tomls.insert(crate_name, content);
        }
    }

    let nodes: Vec<String> = crate_paths.keys().cloned().collect();
    let mut edge_set: BTreeSet<DependencyEdge> = BTreeSet::new();

    for (from_name, manifest_text) in &crate_tomls {
        let from_rel = crate_paths
            .get(from_name)
            .map_or(from_name.as_str(), String::as_str);

        for target_name in &nodes {
            if target_name == from_name {
                continue;
            }
            let declared = manifest_text.lines().any(|line| {
                let trimmed = line.trim();
                trimmed.starts_with(target_name)
                    && (trimmed.contains('=') || trimmed.contains(".workspace"))
            });
            if declared {
                let forbidden = is_forbidden_edge(from_rel, target_name, config);
                edge_set.insert(DependencyEdge {
                    from: from_name.clone(),
                    to: target_name.clone(),
                    forbidden,
                });
            }
        }
    }

    DependencyGraph {
        project: config.project.name.clone(),
        nodes,
        edges: edge_set.into_iter().collect(),
    }
}

fn build_src_layer_graph(root: &Path, src_dir: &Path, config: &Config) -> DependencyGraph {
    let mut layers: BTreeSet<String> = BTreeSet::new();
    if let Ok(entries) = fs::read_dir(src_dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    layers.insert(name.to_string());
                }
            }
        }
    }

    let nodes: Vec<String> = layers.iter().cloned().collect();
    let mut edge_set: BTreeSet<DependencyEdge> = BTreeSet::new();

    for from_layer in &nodes {
        let layer_dir = src_dir.join(from_layer);
        let from_rel = layer_dir
            .strip_prefix(root)
            .unwrap_or(&layer_dir)
            .to_string_lossy()
            .replace('\\', "/");

        for entry in WalkDir::new(&layer_dir).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(content) = fs::read_to_string(entry.path()) else {
                continue;
            };
            for line in content.lines() {
                let trimmed = line.trim();
                let is_import = trimmed.starts_with("import ")
                    || trimmed.starts_with("from ")
                    || trimmed.starts_with("use ")
                    || trimmed.contains("require(");
                if !is_import {
                    continue;
                }
                for target in &nodes {
                    if target != from_layer && trimmed.contains(target) {
                        let forbidden = is_forbidden_edge(&from_rel, target, config);
                        edge_set.insert(DependencyEdge {
                            from: from_layer.clone(),
                            to: target.clone(),
                            forbidden,
                        });
                    }
                }
            }
        }
    }

    DependencyGraph {
        project: config.project.name.clone(),
        nodes,
        edges: edge_set.into_iter().collect(),
    }
}

fn parse_cargo_package_name(content: &str) -> Option<String> {
    let mut in_package = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package && trimmed.starts_with("name") {
            if let Some((_, rhs)) = trimmed.split_once('=') {
                let cleaned = rhs.trim().trim_matches('"').trim_matches('\'');
                if !cleaned.is_empty() {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

fn is_forbidden_edge(from_rel: &str, target: &str, config: &Config) -> bool {
    let target_snake = target.replace('-', "_");
    config.architecture.rules.iter().any(|rule| {
        let rule_from = rule.from.trim_end_matches('/');
        let rule_forbid_snake = rule.forbid_import.replace('-', "_");
        from_rel.starts_with(rule_from)
            && (rule.forbid_import == target || rule_forbid_snake == target_snake)
    })
}

impl DependencyGraph {
    #[must_use]
    pub fn to_ascii(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "=== Architecture Graph: {} ===", self.project);
        if self.nodes.is_empty() {
            let _ = writeln!(out, "(nenhum crate ou subdiretorio em src/ encontrado)");
            return out;
        }
        let _ = writeln!(out, "Nodes ({}): {}", self.nodes.len(), self.nodes.join(", "));
        if self.edges.is_empty() {
            let _ = writeln!(out, "Edges: nenhuma dependencia interna detectada.");
        } else {
            let _ = writeln!(out, "Edges ({}):", self.edges.len());
            for edge in &self.edges {
                if edge.forbidden {
                    let _ = writeln!(out, "  {} --X--> {} [FORBIDDEN]", edge.from, edge.to);
                } else {
                    let _ = writeln!(out, "  {} -----> {}", edge.from, edge.to);
                }
            }
        }
        out
    }

    #[must_use]
    pub fn to_mermaid(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "graph TD");
        for node in &self.nodes {
            let id = sanitize_mermaid_id(node);
            let _ = writeln!(out, "    {id}[\"{node}\"]");
        }
        for edge in &self.edges {
            let from_id = sanitize_mermaid_id(&edge.from);
            let to_id = sanitize_mermaid_id(&edge.to);
            if edge.forbidden {
                let _ = writeln!(out, "    {from_id} -. FORBIDDEN .-> {to_id}");
            } else {
                let _ = writeln!(out, "    {from_id} --> {to_id}");
            }
        }
        out
    }
}

fn sanitize_mermaid_id(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}
