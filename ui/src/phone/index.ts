/**
 * The phone screens: what a narrow browser elsewhere shows in place of the full window. A layout
 * of their own, over the same store, `Api` and parts as the desktop's, so that a new kind of
 * message shows in both. Loaded on demand by `components/Screens.tsx`, which alone names this
 * folder (`boundary.test.ts`), so that a wide window never loads them.
 */

// Before every stylesheet of the phone screens' own, which their parts bring along.
import "../styles/touch.css";
import "./phone.css";

export { PhoneScreens } from "./PhoneScreens";
