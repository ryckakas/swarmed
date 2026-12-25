import { Suspense, useEffect } from "react";
import { App, Splash } from "../App";
import { api } from "../api";
import { connect, useStore } from "../store";
import { usePhoneScreens } from "../usePhoneScreens";
import { lazyPart, type MissingPart } from "./lazyPart";
import { ReloadOffer } from "./ReloadOffer";

function MissingPhone(part: MissingPart) {
    return (
        <div className="screens-waiting">
            <ReloadOffer said="The phone screens could not be loaded." {...part} />
        </div>
    );
}

// The one place that names `phone/`, and only to load it once it is shown: a wide window never
// asks for its code (`phone/boundary.test.ts`).
const LoadedPhone = lazyPart(async () => (await import("../phone")).PhoneScreens, MissingPhone);

interface Props {
    /** Whether the phone screens are all it shows, as inside the phone app (`phoneScreens.ts`). */
    always?: boolean;
}

/**
 * The main window's screens: Swarmed's own (`App`), or the phone's in a narrow browser elsewhere
 * (`phoneScreens.ts`). What keeps the store in step with the core is here, over both, so that
 * nothing is missed or read twice as one makes room for the other.
 */
export function Screens({ always = false }: Props) {
    const phone = usePhoneScreens(always);
    // Before the store opens what the last page showed, which is then read as it is on screen.
    useEffect(() => useStore.getState().showOnePane(phone), [phone]);
    useEffect(() => connect(api), []);
    if (!phone) {
        return <App />;
    }
    return (
        <Suspense
            fallback={
                <div className="screens-waiting">
                    <Splash />
                </div>
            }
        >
            <LoadedPhone always={always} />
        </Suspense>
    );
}
