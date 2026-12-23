import { useEffect, useState } from "react";
import { api } from "../api";
import type { PairedDevice, PairingStart, RemoteStatus, Settings } from "../api/types";
import {
    countdown,
    deviceSaid,
    listensSaid,
    qrModules,
    qrWidth,
    reachSaid,
    secondsLeft,
    shellSwitchLocked,
    viewsPortOf,
} from "../remoteAccess";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { Copyable } from "./Copyable";
import { ChangesRow, Row } from "./SettingsRow";
import { Skeleton } from "./Skeleton";
import { Switch } from "./Switch";

/** The light modules around a QR code, which the core leaves out and a scanner needs. */
const QUIET_ZONE = 4;

/**
 * Remote access, in Settings: the switch, with all it opens listed beside it; a second for
 * terminals and the task's browser (`remote_shell`), which only counts while the first is on and
 * is turned on only then, but off at any time (`shellSwitchLocked`);
 * where it listens, or why it reaches no other device; a one-time code to pair a device with;
 * and the devices paired, each with Revoke. Only the Mac's own window shows it: a window
 * elsewhere never sees or changes settings or pairing.
 */
export function RemoteSettings({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const on = settings.remote_access;
    const port = settings.remote_port;
    const status = useRemoteStatus(on, port);
    const [code, setCode] = useState<PairingStart | "asking" | null>(null);
    const devices = useDevices();
    const shellLocked = shellSwitchLocked(settings);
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
            <Row label="Where it listens">
                <Reach status={status} />
            </Row>
            <Row
                label="Pair a device"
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
                    {code === null ? "Pair a device" : "New code"}
                </button>
            </Row>
            {code !== null && <PairingCode code={code} onDone={() => setCode(null)} />}
            <Devices devices={devices.list} onRevoke={devices.revoke} />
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

/** A QR code drawn as squares from its rows of `1`s and `0`s, in its quiet zone. */
function QrCode({ rows, label }: { rows: string[]; label: string }) {
    const width = qrWidth(rows);
    const margin = QUIET_ZONE;
    const side = width + 2 * margin;
    return (
        <svg
            className="pairing-qr"
            viewBox={`${-margin} ${-margin} ${side} ${side}`}
            role="img"
            aria-label={label}
            shapeRendering="crispEdges"
        >
            <rect x={-margin} y={-margin} width={side} height={side} className="pairing-qr-light" />
            {qrModules(rows).map(({ x, y }) => (
                <rect key={`${x},${y}`} x={x} y={y} width={1} height={1} />
            ))}
        </svg>
    );
}

/**
 * The devices paired, read when shown and again whenever the core says one was paired or revoked
 * (`pairedDevicesChanged`), so a code redeemed shows its device at once; and a revoke of one.
 * `null` until first read.
 */
function useDevices() {
    const changed = useStore((state) => state.pairedDevicesChanged);
    const [list, setList] = useState<PairedDevice[] | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: a change told means read again
    useEffect(() => {
        let current = true;
        api.pairingDevices().then(
            (devices) => current && setList(devices),
            useStore.getState().report,
        );
        return () => {
            current = false;
        };
    }, [changed]);
    const revoke = (id: number) => {
        api.pairingRevoke(id).then(setList, useStore.getState().report);
    };
    return { list, revoke };
}

/** The devices paired, each with when it was paired and last seen, and Revoke. */
function Devices(props: { devices: PairedDevice[] | null; onRevoke(id: number): void }) {
    const { devices, onRevoke } = props;
    const now = new Date();
    return (
        <div className="settings-row remote-devices-row">
            <div>
                <p className="settings-label">Paired devices</p>
                <p className="settings-hint">
                    Revoking a device shuts it out at once: its open page asks to be paired again.
                </p>
            </div>
            {devices === null ? (
                <ul className="remote-devices" aria-busy="true">
                    {[0, 1].map((row) => (
                        <li key={row} className="remote-device">
                            <Skeleton width="10em" />
                            <Skeleton width="18em" />
                        </li>
                    ))}
                </ul>
            ) : (
                <ul className="remote-devices">
                    {devices.length === 0 && (
                        <li className="settings-hint">No device is paired.</li>
                    )}
                    {devices.map((device) => (
                        <li key={device.id} className="remote-device">
                            <span className="remote-device-name">{device.name}</span>
                            <span className="settings-hint">{deviceSaid(device, now)}</span>
                            <button
                                type="button"
                                className="button button-danger"
                                aria-label={`Revoke ${device.name}`}
                                onClick={() => onRevoke(device.id)}
                            >
                                Revoke
                            </button>
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}
