import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { LinkError } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { Project, Session } from "../api/types";
import type { SearchStep } from "../searching";
import { useStore } from "../store";
import { goFrom } from "./searchGoing";

const REOPENS: SearchStep = { kind: "reopen", sessionId: 14 };
const BRINGS_BACK: SearchStep = { kind: "bring-back", project: "storefront", task: "dark-mode" };
const before = useStore.getState();

const open = vi.fn(async () => undefined);
const showPhoneNew = vi.fn();
const report = vi.fn();
const refresh = vi.fn(async () => undefined);
/** Answers for the Mac, once the test says that it has. */
let answer: (error?: Error) => void;

function asked<T>(value: T) {
    return () =>
        new Promise<T>((resolve, reject) => {
            answer = (error) => (error ? reject(error) : resolve(value));
        });
}

const idOf = (projects: Project[], name: string) =>
    projects.flatMap((project) => project.tasks).find((task) => task.name === name)?.id;

describe("what a result of the search does", () => {
    beforeEach(() => {
        useStore.setState({
            projects: sampleProjects(),
            phoneTab: "search",
            selectedSessionId: null,
            searchWords: "notes",
            tidying: null,
            phoneSearch: { shown: null, going: null },
            open,
            showPhoneNew,
            report,
            refresh,
            bringBack: vi.fn(asked(undefined)),
        });
        vi.spyOn(api, "sessionReopen").mockImplementation(asked({ id: 14 } as Session));
    });
    afterEach(() => {
        vi.restoreAllMocks();
        vi.clearAllMocks();
        useStore.setState(before, true);
    });

    it("opens an open session at once", async () => {
        await goFrom("a", { kind: "open", sessionId: 1 });
        expect(open).toHaveBeenCalledExactlyOnceWith(api, 1);
        expect(api.sessionReopen).not.toHaveBeenCalled();
    });

    it("leads to New for a repository, and for a task by its id", async () => {
        const id = idOf(useStore.getState().projects, "fix-login-redirect");
        await goFrom("a", { kind: "new", project: "storefront", task: null });
        expect(showPhoneNew).toHaveBeenLastCalledWith({ home: "storefront" });
        await goFrom("b", { kind: "new", project: "storefront", task: "fix-login-redirect" });
        expect(showPhoneNew).toHaveBeenLastCalledWith({ home: "storefront", task: id });
    });

    it("reopens a closed session, reads the tree, and only then opens it", async () => {
        const going = goFrom("a", REOPENS);
        expect(useStore.getState().phoneSearch.going).toBe("a");
        expect(open).not.toHaveBeenCalled();
        answer();
        await going;
        expect(refresh).toHaveBeenCalledBefore(open);
        expect(open).toHaveBeenCalledExactlyOnceWith(api, 14);
        expect(useStore.getState().phoneSearch.going).toBeNull();
    });

    it("brings a task back, then leads to New for it", async () => {
        const going = goFrom("a", BRINGS_BACK);
        expect(showPhoneNew).not.toHaveBeenCalled();
        answer();
        await going;
        const id = idOf(useStore.getState().projects, "dark-mode");
        expect(useStore.getState().bringBack).toHaveBeenCalledWith(api, "storefront", "dark-mode");
        expect(showPhoneNew).toHaveBeenCalledExactlyOnceWith({ home: "storefront", task: id });
    });

    it("does nothing at a second press while the Mac is still asked, wherever that lands", async () => {
        const going = goFrom("a", REOPENS);
        await goFrom("a", REOPENS);
        await goFrom("b", { kind: "open", sessionId: 1 });
        expect(api.sessionReopen).toHaveBeenCalledTimes(1);
        expect(open).not.toHaveBeenCalled();
        answer();
        await going;
        expect(open).toHaveBeenCalledExactlyOnceWith(api, 14);
    });

    const elsewhere: [string, Partial<ReturnType<typeof useStore.getState>>][] = [
        ["on another tab", { phoneTab: "tasks" }],
        ["in a conversation", { selectedSessionId: 1 }],
        ["at other words", { searchWords: "notes from" }],
        ["in a sheet", { tidying: { open: 1 } }],
    ];
    it.each(elsewhere)("opens nothing once the user is %s", async (_, moved) => {
        const going = goFrom("a", REOPENS);
        useStore.setState(moved);
        answer();
        await going;
        expect(open).not.toHaveBeenCalled();
        expect(report).not.toHaveBeenCalled();
        expect(useStore.getState().phoneSearch.going).toBeNull();
    });

    it("says what went wrong, opens nothing, and can be pressed again", async () => {
        const going = goFrom("a", REOPENS);
        const lost = new LinkError();
        answer(lost);
        await going;
        expect(report).toHaveBeenCalledExactlyOnceWith(lost);
        expect(open).not.toHaveBeenCalled();
        void goFrom("a", REOPENS);
        expect(api.sessionReopen).toHaveBeenCalledTimes(2);
        answer();
    });
});
