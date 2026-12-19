import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Choice } from "../autocomplete";
import { Autocomplete } from "./Autocomplete";

/** Choices that are no branches: the component is handed them as it is handed branches. */
const SIZES: Choice[] = [
    { value: "", label: "As the theme has it", always: true },
    { value: "s", label: "Small" },
    { value: "m", label: "Medium" },
    { value: "l", label: "Large" },
];

const drawn = (value: string) =>
    renderToStaticMarkup(
        createElement(Autocomplete, { label: "Size", value, onChange: () => {}, choices: SIZES }),
    );

describe("Autocomplete", () => {
    it("shows the chosen choice's label on a chip that says it opens a list, closed", () => {
        const chip = drawn("m");
        expect(chip).toContain('aria-haspopup="listbox"');
        expect(chip).toContain('aria-expanded="false"');
        expect(chip).toContain('aria-label="Size: Medium"');
        expect(chip).toContain(">Medium</button>");
        // Closed, there is no list to read or choose from.
        expect(chip).not.toContain('role="listbox"');
    });

    it("never presents a value as another choice's label", () => {
        expect(drawn("xl")).toContain('aria-label="Size: xl"');
        expect(drawn("")).toContain(">As the theme has it</button>");
    });

    it("says under the pointer what its caller asks, else the choice's label", () => {
        expect(drawn("m")).toContain('title="Medium"');
        const titled = renderToStaticMarkup(
            createElement(Autocomplete, {
                label: "Size",
                value: "m",
                onChange: () => {},
                choices: SIZES,
                face: "Med…",
                title: "Medium, as the theme draws it",
            }),
        );
        expect(titled).toContain('title="Medium, as the theme draws it"');
        expect(titled).toContain('aria-label="Size: Medium"');
    });

    it("is a button, which sends no form it is in", () => {
        expect(drawn("s")).toContain('type="button"');
    });

    it("draws its chip with its caller's class, and a choice in a group as any other", () => {
        const grouped = renderToStaticMarkup(
            createElement(Autocomplete, {
                label: "Model",
                value: "claude-fable-5-1",
                onChange: () => {},
                choices: [
                    { value: "", label: "Default model", hint: "What Claude Code chooses" },
                    { value: "claude-fable-5-1", label: "Fable 5.1", group: "Pinned versions" },
                ],
                folded: ["Pinned versions"],
                className: "model-picker",
            }),
        );
        expect(grouped).toContain('class="picker autocomplete-chip model-picker"');
        expect(grouped).toContain('aria-label="Model: Fable 5.1"');
        expect(grouped).toContain(">Fable 5.1</button>");
        expect(drawn("m")).toContain('class="picker autocomplete-chip"');
    });

    it("only adds when kept on nothing: named by its label, with its own face, drawn unset", () => {
        const adding = renderToStaticMarkup(
            createElement(Autocomplete, {
                label: "Also run on another agent or model",
                value: "",
                onChange: () => {},
                choices: SIZES.filter((choice) => choice.value !== ""),
                face: "Also run on…",
                unset: true,
            }),
        );
        expect(adding).toContain('aria-label="Also run on another agent or model"');
        expect(adding).toContain('title="Also run on another agent or model"');
        expect(adding).toContain('data-unset="true"');
        expect(adding).toContain(">Also run on…</button>");
        // A chip that chooses is drawn as one.
        expect(drawn("m")).not.toContain("data-unset");
    });
});
