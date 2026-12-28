import type { Api } from "./client";
import type { Supervision } from "./types";

// What the sample's Mac takes from its own window and refuses from any other device: a session that
// never asks (`from_device.rs` in the core, where the rule and its reasons are). The sample's
// agents propose no schedule or watch, and its plans go on in auto mode, so neither is here.

/** What the Mac says to a device that asks for it, as the core words it. */
export const NEVER_ASKS_REFUSED =
    '"Never ask" (`bypass`), in which an agent asks nothing, can be chosen only on the Mac itself: nothing was changed';

function refuse(supervision: Supervision) {
    if (supervision === "bypass") {
        throw NEVER_ASKS_REFUSED;
    }
}

/** Whether session `id` is one that never asks, as the user set it on the Mac. */
async function neverAsks(api: Api, id: number): Promise<boolean> {
    const tasks = (await api.overview()).flatMap((project) => project.tasks);
    const session = tasks.flatMap((task) => task.sessions).find((one) => one.id === id);
    return session?.supervision === "bypass";
}

/**
 * `api` as the Mac answers a paired device: it starts no session that never asks and puts none in
 * that, while one that is in it stays so as its model or effort changes. Where new sessions start in
 * it on the Mac, a device is told that they start asking.
 */
export function toDevice(api: Api): Api {
    return {
        ...api,
        settings: async () => {
            const settings = await api.settings();
            const usual = settings.default_supervision;
            return { ...settings, default_supervision: usual === "bypass" ? "ask" : usual };
        },
        sessionNew: async (project, task, setup) => {
            refuse(setup.supervision);
            return api.sessionNew(project, task, setup);
        },
        taskStart: async (project, name, start) => {
            refuse(start.setup.supervision);
            return api.taskStart(project, name, start);
        },
        sessionConfigure: async (id, settings) => {
            if (!(await neverAsks(api, id))) {
                refuse(settings.supervision);
            }
            return api.sessionConfigure(id, settings);
        },
    };
}
