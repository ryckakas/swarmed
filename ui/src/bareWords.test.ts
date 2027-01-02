import { type Expression, type Node, type SourceFile, SyntaxKind } from "typescript/ast";
import {
    isArrayLiteralExpression,
    isBinaryExpression,
    isCallExpression,
    isCaseClause,
    isFunctionLike,
    isPropertyAccessExpression,
    isStringLiteral,
    isSwitchStatement,
    isTypePredicateNode,
} from "typescript/ast/is";
import { createFileSystemWithLib } from "typescript/fs";
import { API, type Checker, type Project, type Type, TypeFlags } from "typescript/sync";
import { describe, expect, it } from "vitest";

/*
 * Nothing new compares a plain `string` with a bare word. A value from a set Swarmed knows has a
 * type that names the set, a union of its words (`docs/decisions/0016-closed-sets-are-types.md`):
 * against one the compiler refuses a word that is not in it, against a `string` it takes any.
 *
 * The sources are read with the compiler's own types. A word is a written-out string as the names
 * of such values are written: lowercase letters, digits, `_` and `-`, two or more of them. So the
 * name of a key (`Enter`), a method with a slash and a sentence are none. It counts beside `===`
 * and `!==`, in a `case`, and in a written-out list that is asked with `includes`, where what it is
 * compared with may be any `string`.
 *
 * Text from outside has to be compared somewhere. So these pass:
 *
 * - a function that says what type a text is of (`word is Theme`);
 * - a value that a `.d.ts` declares as a `string`, as the browser's own and a package's are
 *   (`event.type`), and one of type `unknown` or `any`, which is still being read;
 * - the files on `READS`, which read what others wrote. A new one is added with its reason;
 * - the places on `LISTED`, with how many words there are in a file and why. Most are still to be
 *   given a type. The list only gets shorter: a word fewer than it says fails as well.
 *
 * Tests are left out, and so is the sample data of `pnpm dev` (`api/mock*.ts`), which plays the core
 * and goes by the names of its own samples.
 *
 * What this does not see is for whoever reads the change: a set that is only passed on, a word that
 * goes by way of a constant, and a set of Swarmed's own in a file on `READS`. The core and the
 * command have `crates/core/tests/integration/bare_words.rs`.
 */

/** The files that pass, by why they do. */
const READS: Readonly<Record<string, readonly string[]>> = {
    "the tree that Markdown is read into, and the tags and attributes of HTML": [
        "issueHtml.ts",
        "math.ts",
    ],
    "what an agent, an app in a frame or a picture's bytes say": [
        "githubMentions.ts",
        "images.ts",
        "mcpApps.ts",
        "taskNotices.ts",
    ],
    "what the browser says of a press": ["devicePane.ts", "phone/useHold.ts"],
    "what was kept as text, or chosen in a menu, made a type as it is read": [
        "devices.ts",
        "game/audio.ts",
        "keptDrafts.ts",
    ],
};

/** A file, how many words it has, and why. */
type Listed = readonly [file: string, words: number, why: string];

// Why a place stays, for good.
const AGE = "stays: an age, as it is shown";
const ACCOUNT = "stays: the name of the main account";
const COMMAND = "stays: a command of an agent's, by its name";
const KEPT = "stays: a yes or no that the browser kept";

// What is still to be given a type.
const ANSWER = "to be moved: the button that a request was answered with";
const BACKGROUND = "to be moved: the kind of what an agent left running";
const CHANGED = "to be moved: which part of the configuration changed";
const CHOSEN = "to be moved: what was chosen in a `Segmented`, which gives any string";
const CLOUD = "to be moved: how a task in the cloud stands";
const CONTEXT = "to be moved: the kind of a part of the context window";
const DIALOG = "to be moved: the kind of a page's dialog";
const KEY_SOURCE = "to be moved: where an agent found its credentials";
const MCP_SERVER = "to be moved: an MCP server's state, its kind and whose it is";
const MENU = "to be moved: an item of the menu bar";
const MERGE_STATE = "to be moved: whether GitHub would merge a pull request";
const OUTPUT = "to be moved: what is said above an output, a union that any string is in";
const REVIEW = "to be moved: what a pull request's reviewers decided";
const SCREEN = "to be moved: which of an agent's own screens it is";
const THEME = "to be moved: the theme, which the settings have a type for";
const USAGE = "to be moved: the status of a usage limit";

/** The places there are. A file with words of two kinds is here twice. */
const LISTED: readonly Listed[] = [
    ["awake.ts", 2, CHOSEN],
    ["background.ts", 2, BACKGROUND],
    ["backgroundOutput.ts", 2, OUTPUT],
    ["builtinMcp.ts", 2, MCP_SERVER],
    ["cloud.ts", 4, CLOUD],
    ["components/Background.tsx", 1, BACKGROUND],
    ["components/BrowserPane.tsx", 3, DIALOG],
    ["components/BrowserSites.tsx", 1, CHOSEN],
    ["components/Changes.tsx", 1, CHOSEN],
    ["components/InboxDialog.tsx", 1, ANSWER],
    ["components/IssuesDialog.tsx", 1, CHOSEN],
    ["components/McpSettings.tsx", 7, MCP_SERVER],
    ["components/NewTaskParts.tsx", 1, AGE],
    ["components/PullRequest.tsx", 1, REVIEW],
    ["components/Transcript.tsx", 2, SCREEN],
    ["merging.ts", 12, MERGE_STATE],
    ["merging.ts", 3, REVIEW],
    ["outside.ts", 1, AGE],
    ["rateLimit.ts", 3, USAGE],
    ["spend.ts", 2, KEY_SOURCE],
    ["statusline.ts", 1, COMMAND],
    ["statusline.ts", 1, CONTEXT],
    ["store.ts", 1, KEPT],
    ["store.ts", 5, MENU],
    ["store.ts", 7, CHANGED],
    ["switching.ts", 1, ACCOUNT],
    ["terminalLook.ts", 2, THEME],
    ["transcript.ts", 1, KEY_SOURCE],
    ["usageAsk.ts", 1, USAGE],
];

/** What to do instead, as `docs/development/ui.md` says it too. */
const WHAT_TO_DO = `
A value from a set Swarmed knows is a union of its words, and no string (docs/decisions/0016-closed-sets-are-types.md):
- give the field, the parameter or the state that type: in api/types.ts for what the core sends, with the core's own enum
- make it out of text in one place, where the text is read: a function that says \`word is Theme\`
- a file that only reads what others wrote goes on READS with its reason
The lists are READS and LISTED in ui/src/bareWords.test.ts.`;

/** Where the UI's sources are, in the repository and in the samples below. */
const SOURCES = "/ui/src/";

const LEFT_OUT = /\.test\.tsx?$|\.d\.ts$|\/api\/mock[^/]*$|\/test(Hooks|Pages)\.ts$/;

const WORD = /^[a-z][a-z0-9_-]+$/;

const EQUALS: readonly SyntaxKind[] = [
    SyntaxKind.EqualsEqualsEqualsToken,
    SyntaxKind.ExclamationEqualsEqualsToken,
];

/** A word, and what it is compared with. */
interface Compared {
    subject: Expression;
    word: Expression;
}

/** The lines of the words in each file that has any, by its path below `ui/src`. */
type Places = Map<string, number[]>;

const isWord = (node: Node) => isStringLiteral(node) && WORD.test(node.text);

/** What `node` compares, if it is one that does: each written-out value with its subject. */
function comparedBy(node: Node): Compared[] {
    if (isBinaryExpression(node) && EQUALS.includes(node.operatorToken.kind)) {
        const { left, right } = node;
        return [
            { subject: left, word: right },
            { subject: right, word: left },
        ];
    }
    if (isSwitchStatement(node)) {
        const cases = node.caseBlock.clauses.filter(isCaseClause);
        return cases.map((one) => ({ subject: node.expression, word: one.expression }));
    }
    return isCallExpression(node) ? askedOf(node.expression, node.arguments[0]) : [];
}

/** What a call of `asks` with `subject` compares it with: each of a written-out list's values. */
function askedOf(asks: Expression, subject: Expression | undefined): Compared[] {
    if (!(subject && isPropertyAccessExpression(asks)) || asks.name.text !== "includes") {
        return [];
    }
    const list = asks.expression;
    return isArrayLiteralExpression(list) ? list.elements.map((word) => ({ subject, word })) : [];
}

/** Whether `node` is a function that says what type a text is of. */
const saysType = (node: Node) =>
    isFunctionLike(node) && node.type !== undefined && isTypePredicateNode(node.type);

/** Every word something is compared with in `node` and below it. */
function wordsIn(node: Node): Compared[] {
    if (saysType(node)) {
        return [];
    }
    const found = comparedBy(node).filter(({ word }) => isWord(word));
    node.forEachChild((child) => {
        found.push(...wordsIn(child));
    });
    return found;
}

/** Whether a value of `type` may be any string. */
function isAnyString(type: Type): boolean {
    return type.isUnionType()
        ? type.getTypes().some(isAnyString)
        : (type.flags & TypeFlags.String) !== 0;
}

/** Whether `subject` is declared in a `.d.ts`, and so by the browser or a package. */
function isOthers(subject: Expression, checker: Checker): boolean {
    const named = isPropertyAccessExpression(subject) ? subject.name : subject;
    const declared = checker.getSymbolAtLocation(named)?.valueDeclaration;
    return declared?.path.endsWith(".d.ts") ?? false;
}

/** The lines of `file` with a bare word, one for each. */
function linesOf(file: SourceFile, checker: Checker): number[] {
    const words = wordsIn(file);
    const types = checker.getTypeAtLocation(words.map(({ subject }) => subject));
    const any = words.filter((_, at) => types[at] !== undefined && isAnyString(types[at]));
    const bare = any.filter(({ subject }) => !isOthers(subject, checker));
    return bare.map(({ word }) => file.getLineAndCharacterOfPosition(word.getStart(file)).line + 1);
}

/** The places in every source of the UI that `project` has, and how many sources that is. */
function placesIn({ program, checker }: Project): { places: Places; files: number } {
    const names = program
        .getSourceFileNames()
        .filter((name) => name.includes(SOURCES) && !LEFT_OUT.test(name));
    const places: Places = new Map();
    for (const name of names) {
        const file = program.getSourceFile(name);
        const lines = file ? linesOf(file, checker) : [];
        if (lines.length > 0) {
            places.set(name.slice(name.lastIndexOf(SOURCES) + SOURCES.length), lines);
        }
    }
    return { places, files: names.length };
}

/** What is wrong with `places` by what `reads` and by what is `listed`, a file to a line. */
function differences(
    places: Places,
    reads: readonly string[],
    listed: readonly Listed[],
): string[] {
    const allowed = new Map<string, number>();
    for (const [file, words] of listed) {
        allowed.set(file, (allowed.get(file) ?? 0) + words);
    }
    const gone = reads
        .filter((file) => !places.has(file))
        .map((file) => `${file} is on READS and compares with no word: take it off.`);
    const files = new Set([...places.keys(), ...allowed.keys()]);
    const counted = [...files]
        .filter((file) => !reads.includes(file))
        .flatMap((file) => difference(file, places.get(file) ?? [], allowed.get(file) ?? 0));
    return [...gone, ...counted];
}

/** What is wrong with `file`, which has words in `lines` and is `allowed` so many. */
function difference(file: string, lines: readonly number[], allowed: number): string[] {
    const at = `in lines ${lines.join(", ")}`;
    if (lines.length > allowed) {
        return [`${file} has ${lines.length} bare words ${at}, and ${allowed} are listed.`];
    }
    return lines.length < allowed
        ? [`${file} has ${lines.length} of the ${allowed} listed, ${at}: lower its number.`]
        : [];
}

/** What opens the one project that is read. */
interface Opened {
    openProjects: [string | { uri: string }];
    fileSystem?: ReturnType<typeof createFileSystemWithLib>;
}

/** The places in the project that is `opened` by a compiler that runs in `cwd`, and its sources. */
function placesOf(opened: Opened, cwd?: string) {
    const api = new API({ cwd });
    try {
        const [project] = api.createSnapshot(opened).getProjects();
        if (!project) {
            throw new Error("the project was not opened");
        }
        return placesIn(project);
    } finally {
        api.close();
    }
}

// The whole UI is read with its types, which takes half a second here and more on a busy machine.
const TIME = 60_000;

it("compares no plain string with a bare word that is not listed", { timeout: TIME }, () => {
    const config = { uri: new URL("../../tsconfig.json", import.meta.url).href };
    const { places, files } = placesOf({ openProjects: [config] });
    // That the sources were read at all.
    expect(files).toBeGreaterThan(400);
    const wrong = differences(places, Object.values(READS).flat(), LISTED);
    expect(wrong, `${wrong.join("\n")}\n${WHAT_TO_DO}`).toEqual([]);
});

/** The places in made-up `files` of the UI. */
function placesOfSamples(files: Readonly<Record<string, string>>): Places {
    const sources = Object.entries(files).map(([name, text]) => [SOURCES + name, text] as const);
    const config = JSON.stringify({ compilerOptions: { strict: true }, include: ["ui/src"] });
    const fileSystem = createFileSystemWithLib([["/tsconfig.json", config], ...sources]);
    return placesOf({ openProjects: ["/tsconfig.json"], fileSystem }, "/").places;
}

describe("what is found", { timeout: TIME }, () => {
    /** How many bare words each of these `bodies` has, over values of every sort of type. */
    const wordsOf = (bodies: readonly string[]) => {
        const text = bodies.map(
            (body, at) => `export function f${at}(
                text: string, maybe: string | null, theme: Theme, press: Event, read: any,
            ) { ${body} }`,
        );
        const types = 'type Theme = "dark" | "light";';
        const files = Object.fromEntries(
            text.map((one, at) => [`${at}.ts`, `${types}\n${one}`] as const),
        );
        const places = placesOfSamples(files);
        return bodies.map((_, at) => places.get(`${at}.ts`)?.length ?? 0);
    };

    it("is a word beside a plain string, however it is compared", () => {
        const one = [
            'return text === "dark";',
            'return "dark" !== text;',
            'return maybe === "dark";',
            'return maybe?.trim() === "changes_requested";',
            'return ["new-task", ""].includes(text);',
            'switch (text) { case "dark": return 1; default: return 2; }',
        ];
        expect(wordsOf(one)).toEqual(one.map(() => 1));
        expect(wordsOf(['return text === "dark" || ["dark", "light"].includes(text);'])).toEqual([
            3,
        ]);
    });

    it("is nothing the compiler checks, nobody's word, and nothing still being read", () => {
        const none = [
            'return theme === "dark";',
            'switch (theme) { case "dark": return 1; default: return 2; }',
            'return press.type === "click";',
            'return read.kind === "dark";',
            'return text === "Enter" || text === "a" || text === "" || text === "ui/message";',
            'return text.includes("dark");',
            'const says = (one: string): one is Theme => one === "dark"; return says(text);',
        ];
        expect(wordsOf(none)).toEqual(none.map(() => 0));
    });

    it("is in no test and in none of the sample data", () => {
        const asks = 'export const asks = (text: string) => text === "dark";';
        const places = placesOfSamples({
            "look.test.ts": asks,
            "api/mock.ts": asks,
            "api/mockLook.ts": asks,
            "api/client.ts": `\n${asks}`,
            "phone/look.ts": asks,
        });
        expect([...places]).toEqual([
            ["api/client.ts", [2]],
            ["phone/look.ts", [1]],
        ]);
    });
});

it("fails for more words than are listed, for fewer, and for a file that is gone", () => {
    const places: Places = new Map([
        ["even.ts", [1, 2, 3]],
        ["fewer.ts", [4]],
        ["more.ts", [5, 6]],
        ["new.ts", [7]],
        ["reads.ts", [8]],
    ]);
    const listed: Listed[] = [
        ["even.ts", 1, AGE],
        ["even.ts", 2, THEME],
        ["fewer.ts", 2, THEME],
        ["gone.ts", 1, THEME],
        ["more.ts", 1, THEME],
    ];
    const wrong = differences(places, ["reads.ts", "quiet.ts"], listed);
    expect(wrong.map((said) => said.split(" ")[0])).toEqual([
        "quiet.ts",
        "fewer.ts",
        "more.ts",
        "new.ts",
        "gone.ts",
    ]);
});
