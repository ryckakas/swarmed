//! What each agent has of the skills by itself and what it gets from Swarmed, for every agent
//! there is. Every place that skills are kept in has one named after it here, and one called
//! `same` is in three of them.

use super::*;
use crate::agent_setup::KNOWN;

#[test]
fn a_long_description_is_cut_for_the_list() {
    assert_eq!(told("short"), "short");
    let cut = told(&"x".repeat(500));
    assert_eq!(cut.chars().count(), TOLD_CHARS);
    assert!(cut.ends_with('…'));
}

/// Skills as a list says them, `origin/name` between blanks, in their order.
type Listed = &'static str;

/// Every skill there is for a session in the worktree.
const EVERY: Listed = "swarmed/swarmed claude/claude claude/same codex/codex codex/same \
    opencode/opencode grok/grok cursor/cursor agents/agents plugins/design:plugins \
    repo-claude/repo-claude repo-claude/same repo-agents/repo-agents";

/// What an agent has and gets somewhere.
struct Gets {
    /// What it has by itself.
    has: Listed,
    /// What it is offered.
    offered: Listed,
    /// What a message can call by name with Swarmed handing it over.
    by_name: Listed,
}

/// What is so of one agent.
struct Expected {
    agent: &'static str,
    /// Where it is not known which worktree it works in.
    nowhere: Gets,
    in_worktree: Gets,
    /// The skill that `/same` is replaced by in the worktree, whose description is also what
    /// `same` is said to be for there. `None` where the message goes as it was typed and nothing
    /// is said.
    same: Option<&'static str>,
}

/// Every agent Swarmed knows, in the order it has them, and one it knows nothing of.
const EXPECTED: [Expected; 7] = [
    // Two of its own are called `same` in the worktree and say different things: which it takes
    // is its own to choose.
    Expected {
        agent: "claude",
        nowhere: Gets {
            has: "claude/claude claude/same plugins/design:plugins",
            offered: "swarmed/swarmed codex/codex opencode/opencode grok/grok cursor/cursor \
                agents/agents",
            by_name: "swarmed/swarmed codex/codex opencode/opencode grok/grok cursor/cursor \
                agents/agents",
        },
        in_worktree: Gets {
            has: "claude/claude claude/same plugins/design:plugins repo-claude/repo-claude \
                repo-claude/same",
            offered: "swarmed/swarmed codex/codex opencode/opencode grok/grok cursor/cursor \
                agents/agents repo-agents/repo-agents",
            by_name: "swarmed/swarmed codex/codex opencode/opencode grok/grok cursor/cursor \
                agents/agents repo-agents/repo-agents",
        },
        same: None,
    },
    Expected {
        agent: "codex",
        nowhere: Gets {
            has: "codex/codex codex/same agents/agents",
            offered: "swarmed/swarmed claude/claude opencode/opencode grok/grok cursor/cursor \
                plugins/design:plugins",
            by_name: "codex/codex codex/same agents/agents swarmed/swarmed claude/claude \
                opencode/opencode grok/grok cursor/cursor plugins/design:plugins",
        },
        in_worktree: Gets {
            has: "codex/codex codex/same agents/agents repo-agents/repo-agents",
            offered: "swarmed/swarmed claude/claude opencode/opencode grok/grok cursor/cursor \
                plugins/design:plugins repo-claude/repo-claude",
            by_name: "codex/codex codex/same agents/agents repo-agents/repo-agents \
                swarmed/swarmed claude/claude opencode/opencode grok/grok cursor/cursor \
                plugins/design:plugins repo-claude/repo-claude",
        },
        same: Some("codex/same"),
    },
    Expected {
        agent: "opencode",
        nowhere: Gets {
            has: "opencode/opencode agents/agents",
            offered: "swarmed/swarmed claude/claude claude/same codex/codex grok/grok \
                cursor/cursor plugins/design:plugins",
            by_name: "opencode/opencode agents/agents swarmed/swarmed claude/claude claude/same \
                codex/codex grok/grok cursor/cursor plugins/design:plugins",
        },
        in_worktree: Gets {
            has: "opencode/opencode agents/agents repo-agents/repo-agents",
            offered: "swarmed/swarmed claude/claude claude/same codex/codex grok/grok \
                cursor/cursor plugins/design:plugins repo-claude/repo-claude",
            by_name: "opencode/opencode agents/agents repo-agents/repo-agents swarmed/swarmed \
                claude/claude claude/same codex/codex grok/grok cursor/cursor \
                plugins/design:plugins repo-claude/repo-claude",
        },
        same: Some("claude/same"),
    },
    Expected {
        agent: "antigravity",
        nowhere: OF_THE_SHARED_FOLDER,
        in_worktree: OF_THE_SHARED_FOLDERS,
        same: Some("claude/same"),
    },
    Expected {
        agent: "grok",
        nowhere: Gets {
            has: "claude/claude claude/same grok/grok agents/agents plugins/design:plugins",
            offered: "swarmed/swarmed codex/codex opencode/opencode cursor/cursor",
            by_name: "claude/claude claude/same grok/grok agents/agents plugins/design:plugins \
                swarmed/swarmed codex/codex opencode/opencode cursor/cursor",
        },
        in_worktree: Gets {
            has: "claude/claude claude/same grok/grok agents/agents plugins/design:plugins \
                repo-claude/repo-claude repo-claude/same repo-agents/repo-agents",
            offered: "swarmed/swarmed codex/codex opencode/opencode cursor/cursor",
            by_name: "claude/claude claude/same grok/grok agents/agents plugins/design:plugins \
                repo-claude/repo-claude repo-agents/repo-agents swarmed/swarmed codex/codex \
                opencode/opencode cursor/cursor",
        },
        same: Some("claude/same"),
    },
    Expected {
        agent: "cursor",
        nowhere: Gets {
            has: "claude/claude claude/same codex/codex codex/same grok/grok cursor/cursor \
                agents/agents",
            offered: "swarmed/swarmed opencode/opencode plugins/design:plugins",
            by_name: "claude/claude claude/same codex/codex grok/grok cursor/cursor agents/agents \
                swarmed/swarmed opencode/opencode plugins/design:plugins",
        },
        in_worktree: Gets {
            has: "claude/claude claude/same codex/codex codex/same grok/grok cursor/cursor \
                agents/agents repo-claude/repo-claude repo-claude/same repo-agents/repo-agents",
            offered: "swarmed/swarmed opencode/opencode plugins/design:plugins",
            by_name: "claude/claude claude/same codex/codex grok/grok cursor/cursor agents/agents \
                repo-claude/repo-claude repo-agents/repo-agents swarmed/swarmed opencode/opencode \
                plugins/design:plugins",
        },
        same: Some("claude/same"),
    },
    Expected {
        agent: "goose",
        nowhere: OF_THE_SHARED_FOLDER,
        in_worktree: OF_THE_SHARED_FOLDERS,
        same: Some("claude/same"),
    },
];

/// For an agent whose files Swarmed does not read: it has what is in the folder several agents
/// share, the user's.
const OF_THE_SHARED_FOLDER: Gets = Gets {
    has: "agents/agents",
    offered: "swarmed/swarmed claude/claude claude/same codex/codex opencode/opencode grok/grok \
        cursor/cursor plugins/design:plugins",
    by_name: "agents/agents swarmed/swarmed claude/claude claude/same codex/codex \
        opencode/opencode grok/grok cursor/cursor plugins/design:plugins",
};

/// For the same agent in the worktree: the repository's shared folder too.
const OF_THE_SHARED_FOLDERS: Gets = Gets {
    has: "agents/agents repo-agents/repo-agents",
    offered: "swarmed/swarmed claude/claude claude/same codex/codex opencode/opencode grok/grok \
        cursor/cursor plugins/design:plugins repo-claude/repo-claude",
    by_name: "agents/agents repo-agents/repo-agents swarmed/swarmed claude/claude claude/same \
        codex/codex opencode/opencode grok/grok cursor/cursor plugins/design:plugins \
        repo-claude/repo-claude",
};

/// Made-up files of every agent, in a folder that goes with them.
struct Files {
    _dir: tempfile::TempDir,
    paths: Paths,
    /// Claude Code's, the main account's.
    claude: ClaudeDirs,
    worktree: PathBuf,
}

/// The skills of [`EVERY`], each agent's in a folder of its own.
fn files() -> Files {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path();
    let paths = Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex/config.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        chrome_caches: None,
    };
    let plugin = root.join("design");
    let worktree = root.join("worktree");
    for (folder, skills) in [
        ("data/skills", "swarmed/swarmed"),
        (".claude/skills", "claude/claude claude/same"),
        ("codex/skills", "codex/codex codex/same"),
        ("opencode/skills", "opencode/opencode"),
        ("grok/skills", "grok/grok"),
        ("cursor/skills", "cursor/cursor"),
        (".agents/skills", "agents/agents"),
        ("design/skills", "plugins/plugins"),
        (
            "worktree/.claude/skills",
            "repo-claude/repo-claude repo-claude/same",
        ),
        ("worktree/.agents/skills", "repo-agents/repo-agents"),
    ] {
        for skill in skills.split(' ') {
            write(&root.join(folder), skill);
        }
    }
    let installed = serde_json::json!({ "plugins": {
        "design@official": [{ "scope": "user", "installPath": plugin }],
    }});
    let plugins = root.join(".claude/plugins");
    std::fs::create_dir_all(&plugins).expect("dir");
    let record = plugins.join("installed_plugins.json");
    std::fs::write(record, installed.to_string()).expect("writes");
    Files {
        claude: paths.main_claude(),
        _dir: dir,
        paths,
        worktree,
    }
}

/// Writes `skill`, an `origin/name`, into `folder`: what it is for and what it says both name it.
fn write(folder: &Path, skill: &str) {
    let (_, name) = skill.split_once('/').expect("an origin and a name");
    let own = folder.join(name);
    std::fs::create_dir_all(&own).expect("dir");
    let text = format!("---\nname: {name}\ndescription: {skill}\n---\n\nSteps of {skill}\n");
    std::fs::write(own.join(SKILL_FILE), text).expect("writes");
}

/// `skills` as an [`Expected`] has them.
fn listed(skills: &[Skill]) -> String {
    let keys: Vec<String> = skills
        .iter()
        .map(|skill| key(&skill.origin, &skill.name))
        .collect();
    keys.join(" ")
}

impl Files {
    /// What `agent` has by itself, in the worktree or where none is known.
    fn had(&self, agent: &str, worktree: Option<&Path>) -> String {
        let mut skills = self.paths.skills_with(worktree, &self.claude);
        skills.retain(|skill| reads_itself(agent, &skill.origin));
        listed(&skills)
    }

    fn offered(&self, agent: &str, worktree: Option<&Path>) -> String {
        listed(&self.paths.skills_offered(agent, worktree, &self.claude))
    }

    fn by_name(&self, agent: &str, worktree: Option<&Path>) -> String {
        listed(&self.paths.skills_by_name(agent, worktree, &self.claude))
    }

    /// The skill that `text`, sent to `agent` in the worktree, is replaced by: `None` where it goes
    /// as it was typed, and empty where what goes in its place is no skill of these.
    fn handed(&self, agent: &str, text: &str) -> Option<String> {
        let paths = &self.paths;
        let message = paths.skill_called(agent, &self.worktree, text, &self.claude)?;
        let mut lines = message.lines();
        let says = lines.find_map(|line| line.strip_prefix("Steps of "));
        Some(says.unwrap_or_default().to_string())
    }

    /// What `name` is said to be for on `agent` in the worktree.
    fn said_of(&self, agent: &str, name: &str) -> Option<String> {
        let on = (Some(agent), Some(self.worktree.as_path()));
        self.paths.skill_description(on, name, &self.claude)
    }

    /// Holds that `agent` gets what is `expected`, in the worktree or where none is known.
    fn hold(&self, agent: &str, worktree: Option<&Path>, expected: &Gets) {
        let at = worktree.map_or("nowhere", |_| "in the worktree");
        let gets = [
            self.had(agent, worktree),
            self.offered(agent, worktree),
            self.by_name(agent, worktree),
        ];
        let expected = [expected.has, expected.offered, expected.by_name];
        assert_eq!(gets, expected, "{agent} {at}");
    }
}

/// A new agent fails here until it is said what it has and gets.
#[test]
fn every_agent_has_its_own_skills_and_is_handed_the_others() {
    let known = KNOWN.iter().map(|agent| agent.id);
    assert!(
        known
            .chain(["goose"])
            .eq(EXPECTED.iter().map(|row| row.agent))
    );
    let files = files();
    let worktree = Some(files.worktree.as_path());
    let every = files.paths.skills_with(worktree, &files.claude);
    assert_eq!(listed(&every), EVERY);
    for config in own_configs() {
        let id = config.id();
        assert!(every.iter().any(|skill| skill.origin == id), "{id}");
    }
    for row in &EXPECTED {
        let agent = row.agent;
        files.hold(agent, None, &row.nowhere);
        files.hold(agent, worktree, &row.in_worktree);
        let handed = files.handed(agent, "/same and go on");
        assert_eq!(handed.as_deref(), row.same, "{agent}");
        assert_eq!(files.said_of(agent, "same").as_deref(), row.same, "{agent}");
    }
}

/// Any skill of the name may be the one that answers.
#[test]
fn on_an_agent_not_known_yet_a_skill_is_said_to_be_for_what_all_of_its_name_say() {
    let files = files();
    let said_of = |name: &str| {
        let on = (None, Some(files.worktree.as_path()));
        files.paths.skill_description(on, name, &files.claude)
    };
    // Three are called so, and each says something else.
    assert_eq!(said_of("same"), None);
    assert_eq!(said_of("codex").as_deref(), Some("codex/codex"));
}

/// The file is written as an earlier Swarmed left it: the words in it stay what they are.
#[test]
fn a_skill_kept_back_is_offered_to_no_other_agent_and_stays_its_own_agents() {
    let files = files();
    let hidden = "hidden = [\"claude/same\", \"codex/codex\"]\n";
    std::fs::write(files.paths.data_dir.join("skills.toml"), hidden).expect("writes");
    let worktree = Some(files.worktree.as_path());

    // The next of the name takes the place of Claude Code's.
    assert_eq!(
        files.offered("opencode", worktree),
        "swarmed/swarmed claude/claude codex/same grok/grok cursor/cursor plugins/design:plugins \
         repo-claude/repo-claude"
    );
    let handed = |agent: &str, text: &str| files.handed(agent, text);
    assert_eq!(handed("opencode", "/same").as_deref(), Some("codex/same"));
    assert_eq!(handed("opencode", "/codex"), None);
    // Codex is still handed its own by name.
    assert_eq!(handed("codex", "/codex").as_deref(), Some("codex/codex"));
    // Claude Code still has its own, and is not offered Codex's.
    assert_eq!(
        files.had("claude", None),
        "claude/claude claude/same plugins/design:plugins"
    );
    assert_eq!(
        files.offered("claude", worktree),
        "swarmed/swarmed opencode/opencode grok/grok cursor/cursor agents/agents \
         repo-agents/repo-agents"
    );
    assert_eq!(handed("claude", "/same"), None);
    assert_eq!(handed("claude", "/codex"), None);
}
