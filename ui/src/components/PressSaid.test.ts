import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it } from "vitest";
import { api } from "../api";
import type { RemoteLink } from "../api/client";
import { PressSaid } from "./PressSaid";

const drawn = (pressed: boolean, sought = false) =>
    renderToStaticMarkup(
        createElement(PressSaid, { label: "Keep", going: "Keeping…", pressed, sought }),
    );

describe("what a button that answers says", () => {
    afterEach(() => {
        delete api.remote;
    });

    it("is its label, and once pressed that it is sent, in the app's own window", () => {
        expect(drawn(false)).toBe("Keep");
        expect(drawn(true)).toBe("Keeping…");
    });

    it("has the room of its label and of all it may come to say from the press on elsewhere", () => {
        api.remote = {} as RemoteLink;
        expect(drawn(false)).toBe("Keep");
        const rooms = (html: string) => html.replaceAll(/ data-on="(true|false)"/g, "");
        expect(rooms(drawn(true))).toBe(rooms(drawn(true, true)));
        expect(rooms(drawn(true))).toContain("<span>Keep</span>");
        expect(drawn(true)).toContain('<span data-on="true">Keeping…</span>');
        expect(drawn(true, true)).toContain('<span data-on="true">Checking…</span>');
    });
});
