import { Fragment, useCallback, useEffect, useId, useRef, useState } from "react";
import { api } from "../api";
import type { PairedDevice, PairingStart, RemoteStatus, Settings } from "../api/types";
import {
    countdown,
    deviceParts,
    hasPhoneApp,
    listensSaid,
    pairBrowserLabel,
    reachSaid,
    revokingSaid,
    secondsLeft,
    shellSwitchLocked,
    toUpdateSaid,
    viewsPortOf,
} from "../remoteAccess";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { Copyable } from "./Copyable";
import { KeepAwakeSwitch, PhonePairRow, PhoneReach, PhoneSwitch } from "./PhoneSettings";
import { QrCode } from "./QrCode";
import { ChangesRow, Row } from "./SettingsRow";
import { Skeleton } from "./Skeleton";
import { Switch } from "./Switch";

/**
 * How often the devices are read again while a phone app is among them, in milliseconds. The core
 * tells when a phone connects, changes its way or leaves, but only within its own process. Nobody
 * is told of a connection that lapses, since a note of one counts for 90 seconds (`CONNECTED_FOR`
 * in the core), nor of what another Swarmed notes that answers the phones on the same data.
 */
const PHONES_READ_EVERY = 15_000;

/**
 * Remote access, in Settings: the switch, with all it opens listed beside it; a second for
 * terminals and the task's browser (`remote_shell`), which only counts while the first is on and
 * is turned on only then, but off at any time (`shellSwitchLocked`);
 * where it listens, or why it reaches no other device; a one-time code to pair a device with;
 * and the devices paired, each with Revoke. The phone app's rows (`PhoneSettings.tsx`) stand
 * between them only with `phoneApp`: nobody else is to hear of it. Only the Mac's own window shows
 * any of it: a window elsewhere never sees or changes settings or pairing.
 */
export function RemoteSettings({ settings, phoneApp }: { settings: Settings; phoneApp: boolean }) {
    const change = useStore((state) => state.changeSettings);
    const on = settings.remote_access;
    const port = settings.remote_port;
    const status = useRemoteStatus(on, port);
    const [code, setCode] = useState<PairingStart | "asking" | null>(null);
    const devices = useDevices();
    const shellLocked = shellSwitchLocked(settings);
    const pairBrowser = pairBrowserLabel(phoneApp);
    return (
        <section className="settings-group" aria-label="Remote access">
            <h3>Remote access</h3>
            <ChangesRow
                label="Remote access"
                said="Lets a browser on another of your devices, such as your phone, use Swarmed, once paired with a code from here."
                changes={[
                    listensSaid(port, viewsPortOf(status, port)),
                    "Each view and app is sandboxed into an origin of its own there, so it never reaches a device's pairing.",
                    "A paired device reads every conversation with its views, apps and images, sends messages and pasted images, answers permission requests and questions, stops turns and starts tasks.",
                    "Terminals and the task's browser stay on this Mac unless turned on below; these settings always do.",
                ]}
                after="Agents cannot turn it on, nor pair or revoke a device."
            >
                <Switch
                    label="Remote access"
                    checked={on}
                    onChange={(remote_access) => void change(api, { remote_access })}
                />
            </ChangesRow>
            <ChangesRow
                label="Terminals and the task's browser"
                said="Lets a paired device use them as you do here, while remote access is on."
                changes={[
                    "A paired device can type into a session's terminal: a shell as you on this Mac.",
                    "It opens Claude Code's screens and interactive helpers' terminals, and answers them.",
                    "It drives the task's browser, with what you are signed in to there, and the task's Android emulator.",
                    "A stolen pairing token is then a shell on this Mac: revoke a lost device at once.",
                ]}
                after="Agents cannot turn it on."
            >
                <Switch
                    label="Terminals and the task's browser"
                    checked={settings.remote_shell}
                    disabled={shellLocked}
                    title={shellLocked ? "Turn remote access on first" : undefined}
                    onChange={(remote_shell) => void change(api, { remote_shell })}
                />
            </ChangesRow>
            {phoneApp && <PhoneSwitch settings={settings} />}
            <Row label="Where it listens">
                <Reach status={status} />
            </Row>
            {phoneApp && <PhoneReach />}
            <Row
                label={pairBrowser}
                hint="A one-time code, good for five minutes. Open its address on the device, or scan the QR code there, and give the device a name."
            >
                <button
                    type="button"
                    className="button"
                    disabled={!on || code === "asking"}
                    title={on ? undefined : "Turn remote access on first"}
                    onClick={() => {
                        setCode("asking");
                        api.pairingStart().then(setCode, (error: unknown) => {
                            setCode(null);
                            useStore.getState().report(error);
                        });
                    }}
                >
                    {code === null ? pairBrowser : "New code"}
                </button>
            </Row>
            {code !== null && <PairingCode code={code} onDone={() => setCode(null)} />}
            {phoneApp && <PhonePairRow settings={settings} />}
            {phoneApp && <KeepAwakeSwitch settings={settings} />}
            <Devices devices={devices.list} phoneApp={phoneApp} onRevoke={devices.revoke} />
        </section>
    );
}

/**
 * How remote access stands: read each time the section opens, so a change of Tailscale shows,
 * and again whenever it is turned on or off, its port changes, or the core says it changed
 * (`remoteAccessChanged`), as when another program holds the port.
 */
function useRemoteStatus(on: boolean, port: number): RemoteStatus | null {
    const changed = useStore((state) => state.remoteAccessChanged);
    const [status, setStatus] = useState<RemoteStatus | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: read again when it is turned on or off, moves or is told changed
    useEffect(() => {
        let current = true;
        api.remoteStatus().then(
            (read) => current && setStatus(read),
            () => current && setStatus(null),
        );
        return () => {
            current = false;
        };
    }, [on, port, changed]);
    return status;
}

/** Where remote access listens, or why it reaches no other device; skeleton bars meanwhile. */
function Reach({ status }: { status: RemoteStatus | null }) {
    if (status === null) {
        return (
            <div className="remote-reach" aria-busy="true">
                <Skeleton width="16em" />
                <Skeleton width="16em" />
            </div>
        );
    }
    const said = reachSaid(status);
    return (
        <div className="remote-reach">
            {status.on ? (
                <ul className="remote-addresses">
                    {status.addresses.map((address) => (
                        <li key={address} className="mono">
                            {address}
                        </li>
                    ))}
                </ul>
            ) : (
                <p className="settings-hint">Nowhere: remote access is off.</p>
            )}
            {said !== null && (
                <p className="settings-hint remote-reach-said" role="status">
                    {said}
                </p>
            )}
        </div>
    );
}

/**
 * A code to pair a device with, while it is good: in large letters, as a QR code of its
 * address, and as that address, with how long it has left. Skeletons hold its room while the
 * Mac makes it.
 */
function PairingCode({ code, onDone }: { code: PairingStart | "asking"; onDone(): void }) {
    const now = useNow(code !== "asking");
    if (code === "asking") {
        return (
            <div className="pairing-code" aria-busy="true">
                <Skeleton className="pairing-qr-skeleton" />
                <div className="pairing-said">
                    <Skeleton width="8em" />
                    <Skeleton width="18em" />
                </div>
            </div>
        );
    }
    const left = secondsLeft(code.expires_at, now);
    return (
        <div className="pairing-code">
            {code.url === null ? (
                <div className="pairing-qr pairing-qr-none">
                    No address to scan without Tailscale
                </div>
            ) : (
                <QrCode rows={code.qr} label={`QR code of ${code.url}`} />
            )}
            <div className="pairing-said">
                <p className="mono pairing-letters">{code.code}</p>
                {code.url !== null && (
                    <Copyable text={code.url} className="pairing-url">
                        <span className="mono">{code.url}</span>
                    </Copyable>
                )}
                <p className="settings-hint" role="timer" data-expired={left === 0}>
                    {left === 0
                        ? "This code has expired. Make a new one."
                        : `Good for ${countdown(left)}, and for one device.`}
                </p>
                <button type="button" className="button" onClick={onDone}>
                    Done
                </button>
            </div>
        </div>
    );
}

/**
 * The devices paired, read when shown and again whenever the core says one was paired or revoked,
 * or how a phone is connected changed (`pairedDevicesChanged`), so a code redeemed shows its device
 * at once; and, for what the core tells nobody, every `PHONES_READ_EVERY` while a phone app is
 * among them; and a revoke of one. `null` until first read.
 */
function useDevices() {
    const changed = useStore((state) => state.pairedDevicesChanged);
    const [list, setList] = useState<PairedDevice[] | null>(null);
    // Which read or revoke was asked for last: the answer to an earlier one can come after its.
    const asked = useRef(0);
    const take = useCallback((read: Promise<PairedDevice[]>, failed: (why: unknown) => void) => {
        asked.current += 1;
        const mine = asked.current;
        read.then((devices) => mine === asked.current && setList(devices), failed);
    }, []);
    // biome-ignore lint/correctness/useExhaustiveDependencies: a change told means read again
    useEffect(() => take(api.pairingDevices(), useStore.getState().report), [changed, take]);
    const phones = hasPhoneApp(list);
    useEffect(() => {
        if (!phones) {
            return;
        }
        // One that fails says nothing: what was read stays, and the next one comes soon.
        const again = () => take(api.pairingDevices(), () => undefined);
        const timer = setInterval(again, PHONES_READ_EVERY);
        return () => clearInterval(timer);
    }, [phones, take]);
    const revoke = (id: number) => take(api.pairingRevoke(id), useStore.getState().report);
    return { list, revoke };
}

/** What a device's line says, cut at its end where there is no room for it, and whole on hover. */
function DeviceLine({ device, now, kinds }: { device: PairedDevice; now: Date; kinds: boolean }) {
    const parts = deviceParts(device, now, kinds);
    return (
        <span className="settings-hint" title={parts.map(({ said }) => said).join(" · ")}>
            {parts.map(({ said, mark }, at) => (
                <Fragment key={said}>
                    {at > 0 && " · "}
                    {mark === undefined ? (
                        said
                    ) : (
                        <span className="remote-device-mark" data-mark={mark}>
                            {said}
                        </span>
                    )}
                </Fragment>
            ))}
        </span>
    );
}

/**
 * What the marks in the list mean and what to do, a sentence for each device that has one, in the
 * list's order and with the id that its row names (`idOf`). The name before it is drawn as in the
 * list: the phone chose it, so it is not to read like words of Swarmed's.
 *
 * It comes and goes as phones connect, so it stands last in the section, below the last Revoke, where
 * it moves no control. Nothing may come after it.
 */
function ToUpdate(props: { devices: PairedDevice[]; idOf(device: PairedDevice): string }) {
    const { devices, idOf } = props;
    const marked = devices.flatMap((device) => {
        const said = toUpdateSaid(device);
        return said === null ? [] : [{ device, said }];
    });
    if (marked.length === 0) {
        return null;
    }
    return (
        <div className="remote-devices-update">
            {marked.map(({ device, said }) => (
                <p key={device.id} id={idOf(device)} className="settings-hint">
                    <bdi className="remote-device-name">{device.name}</bdi>: {said}
                </p>
            ))}
        </div>
    );
}

/** Rows as high as those to come. */
function DevicesAwaited() {
    return (
        <ul className="remote-devices" aria-busy="true">
            {[0, 1].map((row) => (
                <li key={row} className="remote-device">
                    <span className="remote-device-name">
                        <Skeleton width="10em" />
                    </span>
                    <span className="settings-hint">
                        <Skeleton width="24em" />
                    </span>
                </li>
            ))}
        </ul>
    );
}

/**
 * One device. What has to be updated is said below the list, by this id (`updateId`) where there is
 * something: for a screen reader it belongs to the row, and to Revoke, which alone takes the
 * keyboard.
 */
function DeviceRow(props: {
    device: PairedDevice;
    now: Date;
    kinds: boolean;
    updateId: string;
    onRevoke(id: number): void;
}) {
    const { device, now, kinds, updateId, onRevoke } = props;
    const update = toUpdateSaid(device) === null ? undefined : updateId;
    return (
        <li className="remote-device" aria-describedby={update}>
            <span className="remote-device-name" title={device.name}>
                {device.name}
            </span>
            <DeviceLine device={device} now={now} kinds={kinds} />
            <button
                type="button"
                className="button button-danger"
                aria-label={`Revoke ${device.name}`}
                aria-describedby={update}
                onClick={() => onRevoke(device.id)}
            >
                Revoke
            </button>
        </li>
    );
}

/**
 * The devices paired, each with when it was paired and last seen, and Revoke; with a phone app among
 * them, also with what each is, how a phone is connected, and whether its app or this Swarmed has to
 * be updated.
 *
 * Every row is one height, and the words above the list go by whether Settings shows the phone app
 * (`phoneApp`), not by what is listed: so no Revoke moves as the list is read, or as a phone
 * connects.
 */
export function Devices(props: {
    devices: PairedDevice[] | null;
    phoneApp: boolean;
    onRevoke(id: number): void;
}) {
    const { devices, phoneApp, onRevoke } = props;
    const now = new Date();
    const kinds = hasPhoneApp(devices);
    const id = useId();
    const idOf = (device: PairedDevice) => `${id}-${device.id}`;
    return (
        <div className="settings-row remote-devices-row">
            <div>
                <p className="settings-label">Paired devices</p>
                <p className="settings-hint">{revokingSaid(phoneApp)}</p>
            </div>
            {devices === null ? (
                <DevicesAwaited />
            ) : (
                <ul className="remote-devices">
                    {devices.length === 0 && (
                        <li className="settings-hint">No device is paired.</li>
                    )}
                    {devices.map((device) => (
                        <DeviceRow
                            key={device.id}
                            device={device}
                            now={now}
                            kinds={kinds}
                            updateId={idOf(device)}
                            onRevoke={onRevoke}
                        />
                    ))}
                </ul>
            )}
            {devices !== null && <ToUpdate devices={devices} idOf={idOf} />}
        </div>
    );
}
