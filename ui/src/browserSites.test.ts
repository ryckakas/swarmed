import { describe, expect, it } from "vitest";
import type { BrowserSite, Project, SiteAnswer, Task } from "./api/types";
import { askSitesLabel, siteAnswerSaid, siteChoiceSaid, siteGroups } from "./browserSites";
import { wordsFor } from "./wording";

const plain = wordsFor("plain");
const colony = wordsFor("colony");

const task = (id: number, name: string) => ({ id, name }) as Task;
const project = (id: number, name: string, tasks: Task[]) => ({ id, name, tasks }) as Project;

let next = 1;
const site = (host: string, place: Partial<BrowserSite> = {}): BrowserSite => ({
    id: next++,
    host,
    allowed: true,
    project_id: null,
    task_id: null,
    ...place,
});

const tree = [
    project(1, "storefront", [task(10, "fix-login"), task(11, "checkout")]),
    project(2, "bonsai-lint", [task(20, "rule-engine")]),
];

/** The groups as names and hosts, to compare in one look. */
const shown = (sites: BrowserSite[], projects = tree) =>
    siteGroups(sites, projects, plain).map((group) => ({
        title: group.title,
        sites: group.sites.map((one) => one.host),
        tasks: group.tasks.map((scope) => [scope.title, scope.sites.map((one) => one.host)]),
    }));

describe("siteGroups", () => {
    it("lists everywhere's first, then each repository in the sidebar's order with its tasks'", () => {
        const sites = [
            site("docs.rs", { project_id: 2 }),
            site("github.com"),
            site("auth.example.com", { task_id: 11 }),
            site("*.stripe.com", { project_id: 1 }),
            site("ads.example.net", { allowed: false }),
            site("login.example.com", { project_id: 1, task_id: 10 }),
        ];
        expect(shown(sites)).toEqual([
            { title: "Everywhere", sites: ["ads.example.net", "github.com"], tasks: [] },
            {
                title: "storefront",
                sites: ["*.stripe.com"],
                tasks: [
                    ["fix-login", ["login.example.com"]],
                    ["checkout", ["auth.example.com"]],
                ],
            },
            { title: "bonsai-lint", sites: ["docs.rs"], tasks: [] },
        ]);
    });

    it("leaves empty lists out, and lists a repository that only its tasks have sites for", () => {
        expect(shown([])).toEqual([]);
        expect(shown([site("example.org", { task_id: 20 })])).toEqual([
            { title: "bonsai-lint", sites: [], tasks: [["rule-engine", ["example.org"]]] },
        ]);
    });

    it("names a repository or a task the tree no longer has by its id, after the rest", () => {
        const sites = [
            site("gone.example.com", { project_id: 9 }),
            site("lost.example.com", { task_id: 99 }),
            site("github.com", { project_id: 1 }),
        ];
        expect(shown(sites)).toEqual([
            { title: "storefront", sites: ["github.com"], tasks: [] },
            { title: "Repository 9", sites: ["gone.example.com"], tasks: [] },
            { title: "Other tasks", sites: [], tasks: [["Task 99", ["lost.example.com"]]] },
        ]);
    });

    it("keys each group and task apart, so each is drawn once", () => {
        const groups = siteGroups(
            [site("a.example", { task_id: 10 }), site("b.example", { task_id: 10 }), site("c")],
            tree,
            plain,
        );
        expect(groups.map((group) => group.key)).toEqual(["everywhere", "project-1"]);
        expect(groups[1]?.tasks.map((scope) => [scope.key, scope.sites.length])).toEqual([
            ["task-10", 2],
        ]);
    });
});

describe("siteAnswerSaid", () => {
    it("says what came of each answer, in the style's words", () => {
        const said = (answer: SiteAnswer) => siteAnswerSaid("docs.example.com", answer, plain);
        expect(said("once")).toBe("You allowed docs.example.com once.");
        expect(said("task")).toBe("You allowed docs.example.com for this task.");
        expect(said("repository")).toBe("You allowed docs.example.com for this repository.");
        expect(said("everywhere")).toBe("You allowed docs.example.com everywhere.");
        expect(said("refused")).toBe("You refused docs.example.com: the page did not open.");
        expect(said("not_answered")).toContain("not answered in time");
        expect(said("gone")).toBe(
            "docs.example.com is no longer asked about: the navigation went before it was answered.",
        );
        expect(said("nobody_to_ask")).toContain("the command line runs this session");
        expect(said("setting_off")).toContain("was turned off");
        expect(siteAnswerSaid("x.example", "task", colony)).toBe(
            `You allowed x.example for this ${colony.terms.task}.`,
        );
    });

    it("says a later Swarmed's answer it does not know without failing", () => {
        const unknown = "for_a_day" as SiteAnswer;
        expect(siteAnswerSaid("x.example", unknown, plain)).toBe("x.example was answered.");
    });
});

describe("the card's words", () => {
    it("names each answer, and the setting, in the style's words", () => {
        expect(siteChoiceSaid("once", plain)).toEqual({
            label: "Allow once",
            sending: "Allowing…",
        });
        expect(siteChoiceSaid("task", colony).label).toBe(`For this ${colony.terms.task}`);
        expect(siteChoiceSaid("repository", plain).label).toBe("For this repository");
        expect(siteChoiceSaid("refuse", plain)).toEqual({ label: "Refuse", sending: "Refusing…" });
        expect(askSitesLabel(plain)).toBe("Ask before agents open a new site");
    });
});
