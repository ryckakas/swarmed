// The sample repositories' memories, as the core reads them from Claude Code's auto-memory
// folder (`memories.rs`): storefront's folder is the one its sessions' `/memory` screen named,
// with the index and four memories, the newest first, one of them with no frontmatter and so
// listed by its file's name; bonsai-lint's is worked out, since none of its sessions showed
// `/memory` yet, and holds the index and one memory, the index linking one more that is gone,
// which the view says is not there; fsum's is worked out too, and is not there yet, so its list
// is empty. A chat is refused, as the core refuses one. Each answer takes `ANSWERS_IN`, so that
// the skeletons show.

import { MEMORY_INDEX } from "../memories";
import type { Api } from "./client";
import type { Memories, Memory, Project } from "./types";

/** How long the sample takes to read the folder or a file, in milliseconds. */
const ANSWERS_IN = 400;

/** One memory of the sample: as the list shows it, and its whole text. */
interface SampleMemory extends Memory {
    text: string;
}

interface SampleFolder {
    /** Whether no session of the repository has shown `/memory` yet to say where it is. */
    guessed: boolean;
    /** The index first, then the newest first; none where the folder is not there. */
    memories: SampleMemory[];
}

/** The index, which the core lists first, by its file's name and what it is. */
function index(text: string): SampleMemory {
    return {
        file: MEMORY_INDEX,
        name: MEMORY_INDEX,
        description: "The index Claude Code loads into every session",
        text,
    };
}

const STOREFRONT: SampleMemory[] = [
    index(`- [Run the tests in Docker](tests-in-docker.md): the suite needs Postgres 16
- [Prices in cents](prices-in-cents.md): every amount is an integer of cents
- [No new dependencies](no-new-dependencies.md): ask before adding a package
- [Staging deploys](staging-notes.md)
`),
    {
        file: "tests-in-docker.md",
        name: "Run the tests in Docker",
        description: "The suite needs Postgres 16, which only the compose file starts",
        text: `---
name: Run the tests in Docker
description: The suite needs Postgres 16, which only the compose file starts
metadata:
  type: project
---

Run \`docker compose up -d db\` before \`npm test\`: the integration tests need **Postgres 16**,
and the one installed on the Mac is 14.

**Why:** a test against 14 passes and then fails in CI, where 16 runs.

**How to apply:** start the database first; never point the tests at the system's.
`,
    },
    {
        file: "prices-in-cents.md",
        name: "Prices in cents",
        description:
            "Every amount is an integer of cents, never a float; format it only where it is shown.",
        text: `---
name: "Prices in cents"
description: >
  Every amount is an integer of cents, never a float;
  format it only where it is shown.
metadata:
  type: project
---

Amounts travel as integers of cents (\`priceCents\`), from the database to the API and the UI.
Only \`formatPrice\` turns one into "€12.50".

| Field | Type |
| --- | --- |
| \`priceCents\` | integer |
| \`currency\` | ISO 4217 code |
`,
    },
    {
        file: "no-new-dependencies.md",
        name: "No new dependencies",
        description: "Ask before adding a package; the team keeps the bundle small",
        text: `---
name: No new dependencies
description: Ask before adding a package; the team keeps the bundle small
metadata:
  type: feedback
---

The user asked to be asked before any \`npm install\` of a new package.

1. Look for a helper in \`src/lib\` first.
2. If one is needed, say which and why, and wait.
`,
    },
    {
        file: "staging-notes.md",
        name: "staging-notes",
        description: "",
        text: `Staging deploys from \`main\` every hour, on the half hour. A change merged at :25 is
live at :30; one merged at :35 waits until :30 of the next hour.
`,
    },
];

const BONSAI_LINT: SampleMemory[] = [
    index(`- [Rule names](rule-names.md): kebab-case, a verb first
- [Old rule prefixes](old-prefixes.md): deleted since, so its link names a memory not there
`),
    {
        file: "rule-names.md",
        name: "Rule names",
        description: "Every rule is named in kebab-case, a verb first, as no-deep-nesting is",
        text: `---
name: Rule names
description: Every rule is named in kebab-case, a verb first, as no-deep-nesting is
---

A rule's name says what it stops: \`no-deep-nesting\`, \`limit-params\`.
`,
    },
];

const SAMPLES: Partial<Record<string, SampleFolder>> = {
    storefront: { guessed: false, memories: STOREFRONT },
    "bonsai-lint": { guessed: true, memories: BONSAI_LINT },
};

/** A folder that is not there yet: worked out, and empty. */
const NONE: SampleFolder = { guessed: true, memories: [] };

/** The folder Claude Code keeps a repository's memories in, named as it names it. */
function folderOf(project: Project): string {
    const named = project.repo_path.replace(/[^A-Za-z0-9]/g, "-");
    return `/Users/you/.claude/projects/${named}/memory`;
}

function wait(): Promise<void> {
    return new Promise((done) => setTimeout(done, ANSWERS_IN));
}

export function memoriesApi(
    projects: () => Project[],
): Pick<Api, "memories" | "memory" | "memoryOpen"> {
    const repository = (name: string) => {
        const project = projects().find((candidate) => candidate.name === name);
        if (!project) {
            throw new Error(`There is no repository named ${name}`);
        }
        if (project.chats) {
            throw new Error("Chats have no repository");
        }
        return project;
    };
    const one = (project: string, file: string) => {
        repository(project);
        const found = (SAMPLES[project] ?? NONE).memories.find((memory) => memory.file === file);
        if (!found) {
            throw new Error(`There is no memory ${file} in the folder`);
        }
        return found;
    };
    return {
        memories: async (project): Promise<Memories> => {
            await wait();
            const { guessed, memories } = SAMPLES[project] ?? NONE;
            return {
                folder: folderOf(repository(project)),
                guessed,
                memories: memories.map(({ text: _text, ...memory }) => memory),
            };
        },
        memory: async (project, file) => {
            await wait();
            return one(project, file).text;
        },
        // A browser has no editor to open it in.
        memoryOpen: async (project, file) => {
            one(project, file);
        },
    };
}
