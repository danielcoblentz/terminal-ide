use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::agent_status::{AgentStatus, StatusSignals, classify_agent_status};
use crate::subagent_nesting::{SubagentFile, nest_subagents};
use crate::transcript_summary::{TranscriptSummary, summarize_transcript};

/// One agent in the tree: a main Claude session, or a sub-agent nested under its parent.
#[derive(Debug, Clone)]
pub struct AgentNode {
    pub id: String,
    pub display_name: String,
    pub transcript_path: PathBuf,
    pub status: AgentStatus,
    pub activity: String,
    pub last_write: SystemTime,
    pub summary: Arc<TranscriptSummary>,
    pub children: Vec<AgentNode>,
}

/// Finds agents under a Claude projects folder, re-reading only transcripts that changed.
pub struct AgentDiscovery {
    projects_root: PathBuf,
    active_within: Duration,
    summaries_by_path: HashMap<PathBuf, CachedSummary>,
    used_this_refresh: HashSet<PathBuf>,
    pub last_errors: Vec<String>,
}

struct CachedSummary {
    modified: SystemTime,
    length: u64,
    summary: Arc<TranscriptSummary>,
}

// PUBLIC API

impl AgentDiscovery {
    pub fn new(projects_root: PathBuf, active_within: Duration) -> Self {
        Self {
            projects_root,
            active_within,
            summaries_by_path: HashMap::new(),
            used_this_refresh: HashSet::new(),
            last_errors: Vec::new(),
        }
    }

    /// Main sessions written within the active window, newest first, each with its sub-agents nested.
    pub fn discover(&mut self, now: SystemTime) -> Vec<AgentNode> {
        self.last_errors.clear();
        self.used_this_refresh.clear();
        let mut agents = Vec::new();
        for project_directory in list_entries(&self.projects_root, &mut self.last_errors) {
            if !project_directory.is_dir() {
                continue;
            }
            for transcript in list_entries(&project_directory, &mut self.last_errors) {
                if transcript
                    .extension()
                    .is_some_and(|extension| extension == "jsonl")
                    && let Some(agent) = self.load_main_session(&transcript, now)
                {
                    agents.push(agent);
                }
            }
        }
        agents.sort_by_key(|agent| std::cmp::Reverse(agent.last_write));
        let used = &self.used_this_refresh;
        self.summaries_by_path.retain(|path, _| used.contains(path));
        agents
    }
}

impl AgentDiscovery {
    fn load_main_session(&mut self, transcript: &Path, now: SystemTime) -> Option<AgentNode> {
        let modified = fs::metadata(transcript)
            .and_then(|metadata| metadata.modified())
            .ok()?;
        if now.duration_since(modified).unwrap_or_default() > self.active_within {
            return None;
        }
        let session_id = transcript.file_stem()?.to_string_lossy().to_string();
        let mut main_node = self.build_node(transcript, &session_id, None, false, now)?;
        let subagents_directory = transcript.with_extension("").join("subagents");
        let subagents = self.load_subagents(&subagents_directory, now);
        main_node.children = nest_subagents(subagents);
        Some(main_node)
    }

    fn load_subagents(&mut self, directory: &Path, now: SystemTime) -> Vec<SubagentFile> {
        if !directory.is_dir() {
            return Vec::new();
        }
        let mut subagents = Vec::new();
        for transcript in list_entries(directory, &mut self.last_errors) {
            if transcript
                .extension()
                .is_none_or(|extension| extension != "jsonl")
            {
                continue;
            }
            let id = transcript
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default();
            let meta = read_subagent_meta(
                &transcript.with_extension("meta.json"),
                &mut self.last_errors,
            );
            let description = meta
                .as_ref()
                .and_then(|meta| meta.get("description"))
                .and_then(Value::as_str);
            let is_finished = meta
                .as_ref()
                .and_then(|meta| meta.get("finished"))
                .is_some_and(|finished| !matches!(finished, Value::Null | Value::Bool(false)));
            let parent_tool_use_id = meta
                .as_ref()
                .and_then(|meta| meta.get("toolUseId"))
                .and_then(Value::as_str)
                .map(str::to_string);
            if let Some(node) = self.build_node(&transcript, &id, description, is_finished, now) {
                subagents.push(SubagentFile {
                    node,
                    parent_tool_use_id,
                });
            }
        }
        subagents
    }

    fn build_node(
        &mut self,
        transcript: &Path,
        id: &str,
        description: Option<&str>,
        is_finished_subagent: bool,
        now: SystemTime,
    ) -> Option<AgentNode> {
        let metadata = match fs::metadata(transcript) {
            Ok(metadata) => metadata,
            Err(error) => {
                self.last_errors.push(format!(
                    "[agent-tree] cannot stat {}: {error}",
                    transcript.display()
                ));
                return None;
            }
        };
        let modified = metadata.modified().unwrap_or(now);
        let summary = self.cached_summary(transcript, modified, metadata.len())?;
        let status = classify_agent_status(&StatusSignals {
            seconds_since_last_write: now.duration_since(modified).unwrap_or_default().as_secs(),
            pending_tool_name: summary.pending_tool_name.clone(),
            turn_ended: summary.turn_ended,
            is_finished_subagent,
        });
        let display_name = description
            .map(str::to_string)
            .or_else(|| summary.title.clone())
            .or_else(|| summary.last_user_prompt.clone())
            .unwrap_or_else(|| id.chars().take(8).collect());
        let activity = match status {
            AgentStatus::Working => summary.last_tool_activity.clone(),
            _ => summary
                .last_user_prompt
                .clone()
                .or_else(|| summary.last_tool_activity.clone()),
        }
        .unwrap_or_default();
        Some(AgentNode {
            id: id.to_string(),
            display_name,
            transcript_path: transcript.to_path_buf(),
            status,
            activity,
            last_write: modified,
            summary,
            children: Vec::new(),
        })
    }

    fn cached_summary(
        &mut self,
        transcript: &Path,
        modified: SystemTime,
        length: u64,
    ) -> Option<Arc<TranscriptSummary>> {
        self.used_this_refresh.insert(transcript.to_path_buf());
        if let Some(cached) = self.summaries_by_path.get(transcript)
            && cached.modified == modified
            && cached.length == length
        {
            return Some(Arc::clone(&cached.summary));
        }
        match summarize_transcript(transcript) {
            Ok(summary) => {
                let summary = Arc::new(summary);
                let cached = CachedSummary {
                    modified,
                    length,
                    summary: Arc::clone(&summary),
                };
                self.summaries_by_path
                    .insert(transcript.to_path_buf(), cached);
                Some(summary)
            }
            Err(error) => {
                self.last_errors.push(error.to_string());
                None
            }
        }
    }
}

fn list_entries(directory: &Path, errors: &mut Vec<String>) -> Vec<PathBuf> {
    match fs::read_dir(directory) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect(),
        Err(error) => {
            errors.push(format!(
                "[agent-tree] cannot list {}: {error}",
                directory.display()
            ));
            Vec::new()
        }
    }
}

fn read_subagent_meta(path: &Path, errors: &mut Vec<String>) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(meta) => Some(meta),
        Err(error) => {
            errors.push(format!(
                "[agent-tree] bad sub-agent meta {}: {error}",
                path.display()
            ));
            None
        }
    }
}
