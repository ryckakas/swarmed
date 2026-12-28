import { Suspense, useEffect } from "react";
import { App, Splash } from "../App";
import { api } from "../api";
import { inPhoneApp } from "../phoneApp";
import { connect, useStore } from "../store";
import { usePhoneScreens } from "../usePhoneScreens";
import { lazyPart, type MissingPart } from "./lazyPart";
import { ReloadOffer } from "./ReloadOffer";

function MissingPhone(part: MissingPart) {
    // The phone app has its own screen over the page until the page says how many layers are open,
    // which the code that is missing would do: nobody could press what this offers.
    useEffect(() => api.remote?.app?.layers(0), []);
    return (
        <div className="screens-waiting">
            <ReloadOffer said="The phone screens could not be loaded." {...part} />
        </div>
    );
}

// The one place that names `phone/`, and only to load it once it is shown: a wide window never
// asks for its code (`phone/boundary.test.ts`).
const phoneCode = () => import("../phone");
const LoadedPhone = lazyPart(async () => (await phoneCode()).PhoneScreens, MissingPhone);

if (inPhoneApp()) {
    // While the page is still empty (`RemoteGate`). Where it fails, the screens ask for it again.
    phoneCode().catch(() => undefined);
}

interface Props {
    /** Whether the phone screens are all it shows, inside the phone app (`phoneScreens.ts`). */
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
            // The phone app had a screen of its own until now, and the next is there in a moment: a
            // picture between the two would only flicker.
            fallback={<div className="screens-waiting">{!always && <Splash />}</div>}
        >
            <LoadedPhone always={always} />
        </Suspense>
    );
}
