import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Api } from "./client";
import { createMockApi } from "./mock";
import {
    CODE_ENDS,
    MOVES_AFTER,
    NUMBER_AFTER,
    OWN_RELAY,
    PATIENCE,
    PHONE_SAMPLES,
    RELAY_AFTER,
    SAMPLE_NUMBER,
    SAMPLE_PHONE_CODE,
    SCANNED_AFTER,
} from "./mockPhone";
import type { AgentEvent, PhonePairingEvent, Settings } from "./types";

/** The sample with `?phone=` asking for `sample`, a pairing started in it, and what was told. */
async function pairing(sample: string) {
    const api = createMockApi(`?phone=${sample}`);
    const told: PhonePairingEvent[] = [];
    await api.onPhonePairing((event) => void told.push(event));
    const starting = api.phonePairingStart();
    const beforeReply = told.map(({ stage }) => stage);
    await vi.advanceTimersByTimeAsync(100);
    const start = await starting;
    return { api, told, start, beforeReply, stages: () => told.map(({ stage }) => stage) };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe("the sample's phone app", () => {
    it("is not there unless the address asks for it", async () => {
        for (const search of ["", "?phone", "?phone=rubbish"]) {
            const api = createMockApi(search);
            expect(await api.settings()).not.toHaveProperty("remote_phone");
            expect(await api.settings()).not.toHaveProperty("remote_push");
            expect(await api.settings()).not.toHaveProperty("remote_push_always");
            expect((await api.phoneStatus()).shown).toBe(false);
            const devices = await api.pairingDevices();
            expect(devices.map(({ kind }) => kind)).toEqual(["browser", "browser"]);
        }
    });

    it("stands as each of its values says", async () => {
        const stands = async (sample: string) => {
            const { shown, connection, said } = await createMockApi(
                `?phone=${sample}`,
            ).phoneStatus();
            expect(shown, sample).toBe(true);
            return { connection, said };
        };
        const none = /so no phone can connect: /;
        expect(await stands("off")).toMatchObject({
            connection: "off",
            said: "The phone app is off, so no phone can reach this Mac.",
        });
        expect((await stands("connecting")).connection).toBe("connecting");
        expect(await stands("norelay")).toEqual({
            connection: { no_relay: { since: expect.any(Number), why: expect.any(String) } },
            said: expect.stringMatching(none),
        });
        expect(await stands("refused")).toEqual({
            connection: { relay_refuses: { since: expect.any(Number), relay: expect.any(String) } },
            said: expect.stringMatching(none),
        });
        expect((await stands("paired")).connection).toHaveProperty("relay");
        // Nobody is paired yet, so the way in waits for a code.
        for (const sample of ["asks", "expired"]) {
            expect((await stands(sample)).connection, sample).toBe("off");
        }
    });

    it("lists the default relays, with a mark at the one in use alone", async () => {
        const marked = async (sample: string) => {
            const status = await createMockApi(`?phone=${sample}`).phoneStatus();
            expect(status.relays_named, sample).toBe(false);
            expect(status.relays, sample).toHaveLength(4);
            return status.relays.filter(({ in_use }) => in_use).length;
        };
        expect(await marked("paired")).toBe(1);
        for (const sample of ["off", "connecting", "norelay", "refused", "asks"]) {
            expect(await marked(sample), sample).toBe(0);
        }
    });

    it("stays at a default relay until one of the user's own answers, and ends a pairing then", async () => {
        const { api, told, stages } = await pairing("own");
        const before = await api.phoneStatus();
        expect(before.relays_named).toBe(true);
        expect(before.relays).toHaveLength(8);
        expect(before.relays.some(({ in_use }) => in_use)).toBe(false);
        expect(before.said).toMatch(/^This Mac is still at the relay .*, which is not in the list/);
        const heard: AgentEvent[] = [];
        await api.onSessionEvent(({ event }) => void heard.push(event));
        await vi.advanceTimersByTimeAsync(MOVES_AFTER);
        const after = await api.phoneStatus();
        expect(after.relays.filter(({ in_use }) => in_use)).toEqual([
            { address: OWN_RELAY, in_use: true },
        ]);
        expect(after.said).toContain(`by the relay ${OWN_RELAY}`);
        expect(heard).toContainEqual({ type: "config_changed", kind: "remote_access" });
        expect(stages()).toEqual(["connecting", "waits", "over"]);
        expect(told.at(-1)?.said).toMatch(/the list of relays was changed/);
    });

    it("says that none of the user's own can be used, and starts no pairing then", async () => {
        const api = createMockApi("?phone=unusable");
        expect(await api.phoneStatus()).toMatchObject({
            connection: { could_not_open: expect.any(String) },
            said: expect.stringMatching(/^No phone can connect: /),
            relays: [],
            relays_named: true,
        });
        await expect(api.phonePairingStart()).rejects.toMatch(/^no phone can be paired: /);
    });

    it("lists phones beside the browsers, one directly connected and one by a relay", async () => {
        const devices = await createMockApi("?phone=paired").pairingDevices();
        const phones = devices.filter(({ kind }) => kind === "phone_app");
        expect(phones.map(({ connected }) => connected)).toEqual(["direct", "relay"]);
        expect(new Set(devices.map(({ id }) => id)).size).toBe(devices.length);
    });

    it("lists phones of every age, with each mark once, one with none and one never heard", async () => {
        const devices = await createMockApi("?phone=versions").pairingDevices();
        const phones = devices.filter(({ kind }) => kind === "phone_app");
        expect(phones.map(({ app }) => app && (app.mark ?? "none"))).toEqual([
            "none",
            "app_behind",
            "app_too_old",
            "host_behind",
            "host_too_old",
            undefined,
        ]);
        // One that is turned away is not connected.
        const away = phones.filter(({ app }) => app?.mark?.endsWith("_too_old"));
        expect(away.map(({ connected }) => connected)).toEqual([undefined, undefined]);
        expect(new Set(devices.map(({ id }) => id)).size).toBe(devices.length);
    });

    it("cuts every phone off while it is off, and keeps them paired", async () => {
        const api = createMockApi("?phone=paired");
        await api.setSettings({ ...(await api.settings()), remote_phone: false });
        const phones = (await api.pairingDevices()).filter(({ kind }) => kind === "phone_app");
        expect(phones).toHaveLength(2);
        expect(phones.every(({ connected }) => connected === undefined)).toBe(true);
        expect(await api.phoneStatus()).toMatchObject({ shown: true, connection: "off" });
    });

    it("tells of a pairing before it has answered which one it is", async () => {
        for (const sample of PHONE_SAMPLES.filter((sample) => sample !== "unusable")) {
            const { beforeReply } = await pairing(sample);
            const first = sample === "refused" ? "no_way_in" : "connecting";
            expect(beforeReply, sample).toEqual([first]);
        }
    });

    it("says that no relay answers only after the while the core waits", async () => {
        const { stages } = await pairing("connecting");
        await vi.advanceTimersByTimeAsync(PATIENCE - 200);
        expect(stages()).toEqual(["connecting"]);
        await vi.advanceTimersByTimeAsync(200);
        expect(stages()).toEqual(["connecting", "no_way_in"]);
    });

    it("pairs the phone that asks once Pair is answered, and lists it", async () => {
        const { api, told, start, stages } = await pairing("asks");
        expect(start.code).toBe(SAMPLE_PHONE_CODE);
        expect(start.qr).toHaveLength(61);
        const heard: AgentEvent[] = [];
        await api.onSessionEvent(({ event }) => void heard.push(event));
        await vi.advanceTimersByTimeAsync(RELAY_AFTER + SCANNED_AFTER + NUMBER_AFTER);
        expect(stages()).toEqual(["connecting", "waits", "scanned", "asks"]);
        expect(told.at(-1)).toMatchObject({ id: start.id, number: SAMPLE_NUMBER });
        const answer = api.phonePairingAnswer(start.id, true);
        await vi.advanceTimersByTimeAsync(300);
        expect(await answer).toBeNull();
        expect(stages().at(-1)).toBe("paired");
        const kinds = (await api.pairingDevices()).map(({ kind }) => kind);
        expect(kinds).toEqual(["browser", "browser", "phone_app"]);
        expect(heard).toContainEqual({ type: "config_changed", kind: "paired_devices" });
    });

    it("pairs nobody when refused, and says why a late or early answer did not count", async () => {
        const { api, start, stages } = await pairing("asks");
        const answered = async (yes: boolean) => {
            const answer = api.phonePairingAnswer(start.id, yes);
            await vi.advanceTimersByTimeAsync(300);
            return answer;
        };
        expect(await answered(true)).toMatch(/did not count/);
        await vi.advanceTimersByTimeAsync(RELAY_AFTER + SCANNED_AFTER + NUMBER_AFTER);
        expect(await answered(false)).toBeNull();
        expect(stages().at(-1)).toBe("over");
        expect(await answered(true)).toMatch(/did not count/);
        expect(await api.pairingDevices()).toHaveLength(2);
    });

    it("ends a pairing by its id, by none and by its time, each told of once", async () => {
        const byId = await pairing("paired");
        await byId.api.phonePairingEnd(byId.start.id + 1);
        expect(byId.stages()).not.toContain("over");
        await byId.api.phonePairingEnd(byId.start.id);
        await byId.api.phonePairingEnd(null);
        await vi.advanceTimersByTimeAsync(RELAY_AFTER);
        expect(byId.stages()).toEqual(["connecting", "over"]);

        const byTime = await pairing("expired");
        await vi.advanceTimersByTimeAsync(RELAY_AFTER + CODE_ENDS);
        expect(byTime.stages()).toEqual(["connecting", "waits", "over"]);
    });
});

describe("notices in the sample's phone app", () => {
    /** How they stand for each device that `api` lists. */
    const listed = async (api: Api) => (await api.pairingDevices()).map(({ push }) => push);

    it("are off, and nothing is said of them, but where the address asks for them", async () => {
        for (const sample of PHONE_SAMPLES.filter((sample) => sample !== "notices")) {
            const api = createMockApi(`?phone=${sample}`);
            expect(await api.settings(), sample).not.toHaveProperty("remote_push");
            expect(new Set(await listed(api)), sample).toEqual(new Set([undefined]));
        }
    });

    it("stand in each way for one phone, and are not there for one, while they are on", async () => {
        const api = createMockApi("?phone=notices");
        const heard: AgentEvent[] = [];
        await api.onSessionEvent(({ event }) => void heard.push(event));
        const changed = async (change: Partial<Settings>) => {
            await api.setSettings({ ...(await api.settings()), ...change });
            return listed(api);
        };
        const browsers = [undefined, undefined];
        const nothing = [...browsers, undefined, undefined, undefined, undefined];
        const each = [...browsers, "on", "lost", "unusable_key", undefined];
        expect(await changed({})).toEqual(each);
        expect(heard).toEqual([]);
        expect(await changed({ remote_push: false })).toEqual(nothing);
        // So that a list on screen is read again at once.
        expect(heard).toEqual([{ type: "config_changed", kind: "paired_devices" }]);
        // Whether they wait while the Mac is used changes nothing of how they stand.
        heard.length = 0;
        expect(await changed({ remote_push_always: true })).toEqual(nothing);
        expect(heard).toEqual([]);
        expect(await changed({ remote_push: true })).toEqual(each);
        for (const off of [{ remote_phone: false }, { remote_phone: true, remote_access: false }]) {
            heard.length = 0;
            expect(await changed(off)).toEqual(nothing);
            expect(heard).toContainEqual({ type: "config_changed", kind: "paired_devices" });
        }
    });
});
