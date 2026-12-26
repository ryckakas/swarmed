import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Api } from "./api/client";
import { createMockApi } from "./api/mock";
import type { SessionEvent } from "./api/types";
import { CONVERSATION_SHOWN, connect, type FileShown, useStore } from "./store";
import { findSession } from "./tree";

// The page the store looks at (`inView`), which is taken as the store is loaded: one in view, and
// looked at for as long as a test says so.
const page = vi.hoisted(() => {
    const document = { visibilityState: "visible", hasFocus: () => true };
    const events = new EventTarget();
    vi.stubGlobal("window", {
        document,
        location: { search: "" },
        addEventListener: events.addEventListener.bind(events),
        removeEventListener: events.removeEventListener.bind(events),
    });
    return { document, looked: () => events.dispatchEvent(new Event("focus")) };
});

/** A session of the sample with an answer nobody has read. */
const SESSION = 5;
const FILE: FileShown = {
    taskId: 1,
    source: { kind: "task", project: "storefront", task: "fix-login-redirect" },
    path: "src/auth/login.ts",
    at: null,
};

const store = () => useStore.getState();
const unread = () => findSession(store().projects, SESSION)?.unread;
const settled = () => new Promise((done) => setTimeout(done, 0));

describe("an answer on the phone screens", () => {
    const mark = vi.fn<Api["sessionMarkRead"]>(async () => undefined);
    let answer: () => void;
    let api: Api;
    let stop: () => void;

    beforeEach(async () => {
        useStore.setState({ ...useStore.getInitialState(), onePane: true });
        page.document.hasFocus = () => true;
        mark.mockClear();
        const mock = createMockApi();
        api = {
            ...mock,
            sessionMarkRead: mark,
            onSessionEvent: async (heard) => {
                const event: SessionEvent = {
                    session_id: SESSION,
                    event: { type: "text", text: "Done." },
                    status: "idle",
                    unread: true,
                };
                answer = () => heard(event);
                return () => undefined;
            },
        };
        stop = connect(api);
        await vi.waitFor(() => expect(store().load).toBe("ready"));
        expect(unread()).toBe(true);
    });
    afterEach(() => stop());

    it("is read as its conversation is opened, and as it comes while that is looked at", async () => {
        await store().open(api, SESSION);
        expect(unread()).toBe(false);
        answer();
        expect(unread()).toBe(false);
        expect(mark).toHaveBeenCalledTimes(2);
    });

    it("stays unread while the task's changes are shown, and is read with the conversation", async () => {
        store().showOnPhone(SESSION, { tab: "changes" });
        await store().open(api, SESSION);
        page.looked();
        answer();
        await settled();
        expect(unread()).toBe(true);
        expect(mark).not.toHaveBeenCalled();
        store().showOnPhone(SESSION, { tab: "talk" });
        expect(unread()).toBe(false);
        expect(mark).toHaveBeenCalledExactlyOnceWith(SESSION);
    });

    it("stays unread under an open file, whatever that lies over", async () => {
        await store().open(api, SESSION);
        store().showOnPhone(SESSION, { file: FILE });
        answer();
        page.looked();
        expect(unread()).toBe(true);
        store().showOnPhone(SESSION, { tab: "changes", file: null });
        expect(unread()).toBe(true);
        store().showOnPhone(SESSION, { tab: "talk" });
        expect(unread()).toBe(false);
    });

    it("stays unread under a view that fills the screen, and is read once that is closed", async () => {
        await store().open(api, SESSION);
        store().showOnPhone(SESSION, { view: "one" });
        answer();
        page.looked();
        expect(unread()).toBe(true);
        store().showOnPhone(SESSION, { view: null });
        expect(unread()).toBe(false);
    });

    it("waits for the page to be looked at, as anywhere", async () => {
        store().showOnPhone(SESSION, { tab: "changes" });
        await store().open(api, SESSION);
        page.document.hasFocus = () => false;
        store().showOnPhone(SESSION, { tab: "talk" });
        expect(unread()).toBe(true);
        page.document.hasFocus = () => true;
        page.looked();
        expect(unread()).toBe(false);
    });

    it("is read in the full window, whatever the phone screens showed of it", async () => {
        const phoneShows = { [SESSION]: { ...CONVERSATION_SHOWN, file: FILE } };
        useStore.setState({ onePane: false, phoneShows });
        await store().open(api, SESSION);
        expect(unread()).toBe(false);
        answer();
        expect(unread()).toBe(false);
    });

    it("is read as the full window takes the place of the changes", async () => {
        store().showOnPhone(SESSION, { tab: "changes" });
        await store().open(api, SESSION);
        expect(unread()).toBe(true);
        store().showOnePane(false);
        expect(unread()).toBe(false);
    });
});
