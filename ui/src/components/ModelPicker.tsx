import type { Choice } from "../autocomplete";
import { PINNED_MODELS } from "../models";
import { useWords } from "../useWords";
import { withArticle } from "../wording";
import { Autocomplete } from "./Autocomplete";

interface Props {
    /** What is chosen, as its accessible name: "Model". */
    label: string;
    /** The model chosen, by its value; empty for none. */
    value: string;
    onChange(value: string): void;
    /** The models offered, by `modelChoices` or one like it, for the account it runs on. */
    choices: Choice[];
    /** A class for the chip, as `Picker`'s `className`. */
    className?: string;
}

/**
 * A menu of models: each by the name its agent gives it, and what the agent says of it laid
 * over the list once the pointer or an arrow is on it; the aliases first, then the pinned
 * versions, folded under one row until it is opened. Typing finds a model in either. The
 * choices are the caller's, so it lists what the account it is for offers.
 */
export function ModelPicker({ label, value, onChange, choices, className }: Props) {
    const { model } = useWords().terms;
    return (
        <Autocomplete
            label={label}
            value={value}
            onChange={onChange}
            choices={choices}
            folded={[PINNED_MODELS]}
            placeholder={`Find ${withArticle(model)}`}
            says={{ loading: "", none: `No ${model} matches` }}
            {...(className === undefined ? {} : { className })}
        />
    );
}
