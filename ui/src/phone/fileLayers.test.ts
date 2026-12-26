import { createElement } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import { BackLayers, type Layer, Layers, type PageHistory } from "../back";
import { CONVERSATION_SHOWN, type FileShown, useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { findSession } from "../tree";
import { FilePage } from "./FilePage";

// With effects that run, as only then a part says that Back closes it.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));
vi.mock("../useKeptRead", async (original) => ({
    ...(await original<typeof import("../useKeptRead")>()),
    useKeptRead: () => null,
}));

const SESSION = 1;
const NO_HISTORY: PageHistory = {
    state: () => null,
    push: () => undefined,
    go: () => undefined,
    onArrived: () => undefined,
};
const FILE: FileShown = {
    taskId: 1,
    source: { kind: "task", project: "storefront", task: "fix-login-redirect" },
    path: "src/auth/login.ts",
    at: { line: 2, side: "new", code: "const b = 3;" },
};

beforeEach(() => {
    forgotten();
    vi.stubGlobal("document", new EventTarget());
});

it("is two layers with a line picked: Back closes the comment, then the file", () => {
    const open: Layer[] = [];
    const layers = new Layers(NO_HISTORY);
    vi.spyOn(layers, "add").mockImplementation((layer) => {
        open.push(layer);
        return () => undefined;
    });
    const projects = sampleProjects();
    const session = findSession(projects, SESSION);
    if (session === undefined) {
        throw new Error("the sample has no such session");
    }
    useStore.getInitialState().projects = projects;
    useStore.setState({ phoneShows: { [SESSION]: { ...CONVERSATION_SHOWN, file: FILE } } });
    drawnAgain(
        createElement(
            BackLayers,
            { value: layers },
            createElement(FilePage, { session, file: FILE }),
        ),
    );
    const shown = () => useStore.getState().phoneShows[SESSION];
    const [file, comment, ...more] = open.sort((one, other) => one.place - other.place);
    expect(more).toEqual([]);
    comment?.close();
    expect(shown()?.file).toEqual({ ...FILE, at: null });
    file?.close();
    expect(shown()?.file).toBeNull();
});
