import { CLAUDE } from "../claude";
import { agentName } from "../providerIcons";
import { asksNothing } from "../unasked";
import type { Api } from "./client";
import type { Session, SessionSetup, Supervision } from "./types";

// What the sample's Mac takes from its own window and refuses from any other device: a session
// whose agent asks nothing (`from_device.rs` in the core, where the rule and its reasons are). The
// sample's agents propose no schedule or watch, and its plans go on in auto mode on Claude Code,
// which asks in it, so neither is here.

/** What the Mac says to a device that asks for `supervision` on an agent, as the core words it. */
export function unaskedRefused(agentId: string, supervision: Supervision): string {
    const mode = supervision === "bypass" ? "Never ask" : "Auto mode";
    return `"${mode}" (\`${supervision}\`), in which ${agentName(agentId)} asks nothing, can be chosen only on the Mac itself: nothing was changed`;
}

async function refuse(api: Api, agentId: string, supervision: Supervision) {
    const agent = (await api.agents()).find(({ id }) => id === agentId);
    if (asksNothing(agent, supervision)) {
        throw unaskedRefused(agentId, supervision);
    }
}

async function refuseStart(api: Api, { agent, supervision }: SessionSetup) {
    await refuse(api, agent ?? CLAUDE, supervision);
}

async function sessionOf(api: Api, id: number): Promise<Session | undefined> {
    const tasks = (await api.overview()).flatMap((project) => project.tasks);
    return tasks.flatMap((task) => task.sessions).find((session) => session.id === id);
}

/**
 * `api` as the Mac answers a paired device: it starts no session whose agent asks nothing and puts
 * none in such a mode, while one that is in it stays so as its model or effort changes. Where new
 * sessions never ask on the Mac, a device is told that they start asking.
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
            await refuseStart(api, setup);
            return api.sessionNew(project, task, setup);
        },
        taskStart: async (project, name, start) => {
            await refuseStart(api, start.setup);
            return api.taskStart(project, name, start);
        },
        sessionConfigure: async (id, settings) => {
            const session = await sessionOf(api, id);
            if (session && session.supervision !== settings.supervision) {
                await refuse(api, session.agent, settings.supervision);
            }
            return api.sessionConfigure(id, settings);
        },
    };
}
