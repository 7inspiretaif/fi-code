use crate::database::PluginStateRecord;
use crate::plugins::{DiscoveredPlugin, LoadedSkillDoc, PluginKind};

struct BuiltinSkillSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    default_enabled: bool,
    content: &'static str,
}

const BUILTIN_SKILLS: &[BuiltinSkillSpec] = &[
    BuiltinSkillSpec {
        id: "builtin-code-quality",
        name: "Clean Code & Refactoring",
        description: "Keeps edits minimal, readable, idiomatic, and aligned with repository conventions.",
        default_enabled: true,
        content: "\
- Read surrounding code and follow existing naming, formatting, and architectural patterns.
- Prefer the smallest focused change that solves the task; avoid unrelated refactors.
- Handle errors explicitly with helpful context instead of silently swallowing them.
- Keep functions cohesive and avoid speculative abstractions or dead code.",
    },
    BuiltinSkillSpec {
        id: "builtin-debug-root-cause",
        name: "Systematic Debugging",
        description: "Guides disciplined root-cause diagnosis before editing code.",
        default_enabled: true,
        content: "\
- Reproduce or inspect exact error messages, stack traces, and failing tests before changing code.
- Form a clear hypothesis for the root cause rather than applying blind trial-and-error patches.
- Fix the underlying cause, not just the visible symptom.
- Re-run the failing check/test after the fix to confirm the issue is resolved.",
    },
    BuiltinSkillSpec {
        id: "builtin-testing-discipline",
        name: "Testing & Verification",
        description: "Ensures changes are verified with targeted builds, checks, and unit tests.",
        default_enabled: true,
        content: "\
- Run the relevant compiler/type checker and unit tests after making code edits.
- Add concise, deterministic tests covering new logic and key edge cases when appropriate.
- Never claim a build or test passed unless the tool actually executed and succeeded.
- Report exact command outputs when failures occur.",
    },
    BuiltinSkillSpec {
        id: "builtin-security-audit",
        name: "Security & Safety Review",
        description: "Checks code for injection, path traversal, auth bugs, and leaked secrets.",
        default_enabled: false,
        content: "\
- Validate and sanitize all untrusted inputs at boundaries (paths, SQL, URLs, shell arguments).
- Enforce workspace sandboxing on file operations and use parameterized queries for SQL.
- Never hardcode or log secrets, API keys, or tokens.
- Flag high-risk permissions or destructive operations clearly for user approval.",
    },
    BuiltinSkillSpec {
        id: "builtin-frontend-ui",
        name: "Modern UI & UX Craft",
        description: "Improves visual hierarchy, spacing, accessibility, and responsiveness for web UI.",
        default_enabled: false,
        content: "\
- Maintain consistent spacing, typography scale, border radii, and dark/light contrast.
- Keep interactive controls accessible with clear titles, focus states, and keyboard support.
- Avoid unnecessary re-renders by memoizing heavy components and batching streaming updates.
- Prefer GPU-composited animations (`transform`, `opacity`) and respect reduced-motion/settings toggles.",
    },
    BuiltinSkillSpec {
        id: "builtin-git-workflow",
        name: "Git & Diff Hygiene",
        description: "Encourages clean diffs, clear commit messages, and safe git operations.",
        default_enabled: false,
        content: "\
- Inspect `git status` and `git diff` to verify only intended files were modified.
- Keep commits/changes atomic with concise, descriptive summaries.
- Never run destructive git commands (`reset --hard`, `push --force`, `clean -fd`) without explicit approval.",
    },
];

pub fn load_builtin_skills(
    states: &[PluginStateRecord],
    project_id: Option<&str>,
) -> Vec<DiscoveredPlugin> {
    BUILTIN_SKILLS
        .iter()
        .map(|spec| {
            let global_state = states
                .iter()
                .find(|s| s.plugin_id == spec.id && s.scope == "global")
                .map(|s| s.enabled);
            let enabled_global = global_state.unwrap_or(spec.default_enabled);

            let enabled_project = project_id.and_then(|pid| {
                states
                    .iter()
                    .find(|s| s.plugin_id == spec.id && s.scope == pid)
                    .map(|s| s.enabled)
            });

            let effective_enabled = enabled_project.unwrap_or(enabled_global);

            DiscoveredPlugin {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                version: "1.0.0".to_string(),
                description: spec.description.to_string(),
                author: Some("FI Code (Built-in)".to_string()),
                kind: PluginKind::Skill,
                scope: "global".to_string(),
                install_path: format!("builtin://{}", spec.id),
                enabled_global,
                enabled_project,
                effective_enabled,
                mcp_server: None,
                tools: Vec::new(),
                skill_docs: vec![LoadedSkillDoc {
                    file_name: "SKILL.md".to_string(),
                    content: spec.content.to_string(),
                }],
                error: None,
            }
        })
        .collect()
}
