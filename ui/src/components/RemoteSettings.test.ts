import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { PairedDevice, PhoneAppMark } from "../api/types";
import type { DevicesListed } from "../remoteAccess";
import { Devices } from "./RemoteSettings";

const BROWSER: PairedDevice = {
    id: 1,
    name: "iPhone",
    kind: "browser",
    paired_at: 0,
    last_seen_at: null,
};
const PHONE: PairedDevice = { ...BROWSER, id: 2, name: "Pixel", kind: "phone_app" };

function marked(id: number, name: string, mark: PhoneAppMark): PairedDevice {
    return { ...PHONE, id, name, app: { version: "0.4.41", mark } };
}

function drawn(devices: PairedDevice[] | null, listed: DevicesListed = "phones"): string {
    return renderToStaticMarkup(
        createElement(Devices, { devices, listed, onRevoke: () => undefined }),
    );
}

/** A name is drawn as in the list, so that it does not read like words of Swarmed's. */
const NAME = '<bdi class="remote-device-name">';

/** The sentences below the list by their ids, with all that is in them. */
function sentences(html: string): Map<string, string> {
    const found = html.matchAll(/<p id="([^"]+)"[^>]*>(.*?)<\/p>/g);
    return new Map([...found].map(([, id = "", said = ""]) => [id, said]));
}

describe("the list of paired devices", () => {
    it("says below it what each mark means, in the list's order, after the last Revoke", () => {
        const html = drawn([
            BROWSER,
            marked(3, "Old", "app_too_old"),
            PHONE,
            marked(4, "Behind", "app_behind"),
            { ...marked(5, "Ahead", "host_behind"), connected: "relay" },
            marked(6, "Far ahead", "host_too_old"),
        ]);
        expect([...sentences(html).values()]).toEqual([
            `${NAME}Old</bdi>: Too old for this Swarmed, so it cannot connect. Install a newer phone app on it. As of its last try to connect.`,
            `${NAME}Behind</bdi>: Works now, but will stop working with a later update of Swarmed. Install a newer phone app on it in time. As of its last connection.`,
            `${NAME}Ahead</bdi>: Works now, but a later phone app will not work with this Swarmed. Update Swarmed here in time.`,
            `${NAME}Far ahead</bdi>: Newer than this Swarmed, so it cannot connect. Update Swarmed here. As of its last try to connect.`,
        ]);
        expect(html.indexOf("<p id=")).toBeGreaterThan(html.lastIndexOf("</button>"));
    });

    it("has each marked row and its Revoke name its sentence for a screen reader, no other", () => {
        const html = drawn([
            BROWSER,
            marked(3, "Old", "app_too_old"),
            PHONE,
            marked(4, "Behind", "app_behind"),
        ]);
        const said = sentences(html);
        const rows = html.split("<li").slice(1);
        for (const described of [
            /^[^>]* aria-describedby="([^"]+)"/,
            /<button[^>]* aria-describedby="([^"]+)"/,
        ]) {
            const named = rows.map((row) => described.exec(row)?.[1]);
            expect(named.map((id) => id && (said.get(id)?.split(":")[0] ?? "nothing"))).toEqual([
                `${NAME}Old</bdi>`,
                undefined,
                `${NAME}Behind</bdi>`,
            ]);
        }
        expect(html).not.toMatch(/aria-live|role="(status|alert)"/);
    });

    it("has nothing below it while nothing has to be updated", () => {
        const fits = { ...PHONE, app: { version: "0.4.41" } };
        for (const devices of [null, [], [BROWSER], [BROWSER, PHONE, fits]]) {
            expect(drawn(devices)).toMatch(/<\/ul><\/div>$/);
        }
    });

    it("has browsers alone as they were: beside the label, nothing cut, and no phone's update", () => {
        const all = [{ ...BROWSER, name: "A long name" }, marked(3, "Old", "app_too_old")];
        const html = drawn(all, "browsers");
        expect(html).toContain('data-wide="false"');
        expect(html).toContain('<span class="remote-device-name">A long name</span>');
        expect(html).not.toMatch(/title=|Old|<p id=/);
        expect(html).toMatch(/<\/ul><\/div>$/);
    });

    it("goes by which list it is, not by what is in it, in how wide it is", () => {
        for (const devices of [null, [], [BROWSER], [BROWSER, PHONE]]) {
            expect(drawn(devices, "all")).toContain('data-wide="true"');
            expect(drawn(devices, "phones")).toContain('data-wide="true"');
            expect(drawn(devices, "browsers")).toContain('data-wide="false"');
        }
    });

    it("has all that a row may cut to read on hover, and only the mark in the mark's colour", () => {
        const html = drawn([marked(3, "A long name", "app_behind")]);
        expect(html).toContain('title="A long name"');
        expect(html).toMatch(
            /title="Phone app 0\.4\.41 · Update in time · Paired [^"]+ · never seen since"/,
        );
        expect(html.match(/<span [^>]*data-mark="app_behind">[^<]*<\/span>/g)).toEqual([
            '<span class="remote-device-mark" data-mark="app_behind">Update in time</span>',
        ]);
    });

    it("has the same words above it whatever is listed, so that they never move it", () => {
        const above = (html: string) => html.slice(0, html.indexOf("<ul"));
        for (const listed of ["all", "browsers", "phones"] as const) {
            const [first, ...others] = [null, [], [BROWSER], [BROWSER, PHONE]].map((devices) =>
                above(drawn(devices, listed)),
            );
            expect(new Set(others)).toEqual(new Set([first]));
        }
        expect(above(drawn([], "phones"))).toMatch(/Revoking a phone/);
        expect(above(drawn([], "all"))).not.toMatch(/phone/);
    });
});
