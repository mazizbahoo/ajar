import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { brand } from '../brand.gen';
import { Symbol } from '../Symbol';
import { t } from '../t';
import '../dialog/dialog.css';
import './camera.css';

/** Mirrors `sync_camera` in `crates/app/src/camera.rs`. */
interface View {
  /** The meeting about to be joined; none for Open Camera itself. */
  meeting: { title: string; countdown: string } | null;
  isAllowed: boolean;
  raised: number;
  mirrored: boolean;
  /** The camera last switched to. */
  device: string | null;
}
type Feed = MediaStream | 'denied' | 'none';

const stop = (feed: Feed | null) => feed instanceof MediaStream && feed.getTracks().forEach((track) => track.stop());

/** A photo takes the best picture there is, a look at oneself a small one. */
async function start(view: View, device = view.device): Promise<Feed> {
  if (!view.isAllowed) return 'denied';
  const [width, height] = view.meeting ? [640, 480] : [1920, 1080];
  const size = { width: { ideal: width }, height: { ideal: height } };
  try {
    return await navigator.mediaDevices.getUserMedia({ video: { ...size, ...(device && { deviceId: { ideal: device } }) } });
  } catch (e) {
    return e instanceof DOMException && e.name === 'NotAllowedError' ? 'denied' : 'none';
  }
}
const cameras = async () => (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'videoinput').map((d) => d.deviceId);

async function photo(video: HTMLVideoElement, mirrored: boolean): Promise<string | null> {
  const canvas = new OffscreenCanvas(video.videoWidth, video.videoHeight);
  const ink = canvas.getContext('2d');
  if (!ink || !canvas.width) return null;
  if (mirrored) ink.setTransform(-1, 0, 0, 1, canvas.width, 0);
  ink.drawImage(video, 0, 0);
  const reader = new FileReader();
  reader.readAsDataURL(await canvas.convertToBlob({ type: 'image/png' }));
  await new Promise((read) => (reader.onloadend = read));
  return typeof reader.result === 'string' ? reader.result.slice(reader.result.indexOf(',') + 1) : null;
}

export function Camera() {
  const [view, setView] = useState<View | null>(null);
  const [feed, setFeed] = useState<Feed | null>(null);
  const [canSwitch, setCanSwitch] = useState(false);
  /** The first picture is there, so the window opens on one and not on black. */
  const [isSettled, setSettled] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const video = useRef<HTMLVideoElement>(null);
  const isBusy = useRef(false);
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        if (event === 'camera') setView(payload as View | null);
      }),
    [],
  );
  const surface = view && (view.meeting ? 1 : 2);
  useEffect(() => {
    if (!view) return;
    let isGone = false;
    void start(view).then(async (next) => {
      if (isGone) return stop(next);
      setFeed(next);
      if (!(next instanceof MediaStream)) return setSettled(true);
      setCanSwitch(!view.meeting && (await cameras()).length > 1);
    });
    return () => {
      isGone = true;
      // The window goes first, then the camera's light.
      bridge.overlay?.({ width: 0, height: 0 });
      setSettled(false);
      setFeed((last) => (stop(last), null));
      setCanSwitch(false);
      isBusy.current = false;
    };
    // Only opening and closing count; the rest of the view changes under a running camera.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [surface]);
  useLayoutEffect(() => {
    if (video.current && feed instanceof MediaStream) video.current.srcObject = feed;
  }, [feed]);
  const raised = view?.raised;
  useLayoutEffect(() => {
    const el = box.current;
    if (!el || !isSettled) return;
    el.focus({ preventScroll: true });
    bridge.overlay?.({ width: el.offsetWidth, height: el.offsetHeight, radius: parseFloat(getComputedStyle(el).borderRadius) });
  }, [isSettled, canSwitch, raised]);
  if (!view || !feed) return null;

  const isLive = feed instanceof MediaStream;
  const close = () => void send('camera.close');
  const take = async () => {
    if (!isLive || !video.current || isBusy.current) return;
    isBusy.current = true;
    void send('camera.photo', { png: await photo(video.current, view.mirrored).catch(() => null) });
  };
  const primary = () => (view.meeting ? void send('camera.join') : void take());
  const switchCamera = async () => {
    if (isBusy.current || !isLive) return;
    isBusy.current = true;
    const all = await cameras();
    const now = feed.getVideoTracks()[0]?.getSettings().deviceId ?? '';
    const next = all[(all.indexOf(now) + 1) % all.length];
    const other = next && next !== now ? await start(view, next) : null;
    // The old one goes on until the new one is there, so the picture never turns black.
    if (other instanceof MediaStream && box.current) {
      setFeed(other);
      stop(feed);
      void send('camera.device', { id: next });
    } else stop(other);
    isBusy.current = false;
  };
  const keys = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') close();
    else if (e.key === 'Enter') !e.repeat && primary();
    else return;
    e.preventDefault();
  };
  return (
    <div
      ref={box}
      className="camera"
      role="dialog"
      aria-label={view.meeting?.title ?? t('Open Camera')}
      tabIndex={-1}
      data-meeting={!!view.meeting || undefined}
      onKeyDown={keys}
      onMouseDown={(e) => {
        if (e.button !== 0 || (e.target as Element).closest('button')) return;
        e.preventDefault();
        bridge.startDrag?.();
      }}
    >
      {isLive ? (
        <video ref={video} autoPlay muted playsInline data-mirrored={view.mirrored || !!view.meeting || undefined} onLoadedData={() => setSettled(true)} />
      ) : (
        <p className="camera-says">
          <Symbol name="video.slash" />
          {feed === 'denied' ? t('%@ has no access to the camera.', brand.name) : t('No camera on this PC.')}
        </p>
      )}
      <footer>
        {view.meeting && (
          <div className="camera-meeting">
            <b>{view.meeting.title}</b>
            <small>{view.meeting.countdown}</small>
          </div>
        )}
        {isLive && !view.meeting && (
          <>
            <button className="modal-button" data-role={view.mirrored ? 'primary' : 'cancel'} aria-pressed={view.mirrored} onClick={() => send('camera.mirror', { on: !view.mirrored })}>
              {t('Mirror')}
            </button>
            {canSwitch && (
              <button className="modal-button" data-role="cancel" onClick={() => void switchCamera()}>
                {t('Switch Camera')}
              </button>
            )}
          </>
        )}
        <span className="spacer" />
        <button className="modal-button" data-role="cancel" title="Esc" onClick={close}>
          {view.meeting ? t('Cancel') : t('Close')}
        </button>
        {(view.meeting || isLive) && (
          <button className="modal-button" data-role="primary" title="↵" onClick={primary}>
            {view.meeting ? t('Join') : t('Take Photo')}
          </button>
        )}
      </footer>
    </div>
  );
}
