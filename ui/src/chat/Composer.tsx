import { useEffect, useLayoutEffect, useRef, type RefObject } from 'react';
import { bridge, send } from '../bridge';
import { IconView } from '../IconView';
import { Symbol } from '../Symbol';
import { t } from '../t';
import { percent, tint, type Mic, type WindowView } from './ChatWindow';

/** So that a long name leaves room for the others, and still tells what kind it is. */
const shortened = (name: string) => {
  const all = [...name];
  return all.length > 16 ? `${all.slice(0, 9).join('')}…${all.slice(-6).join('')}` : name;
};

export function Composer({ view, onContext }: { view: WindowView; onContext: (shown: boolean) => void }) {
  const field = useRef<HTMLTextAreaElement>(null);
  const { epoch } = view;
  useLayoutEffect(() => {
    const el = field.current!;
    if (el.value === view.draft) return;
    el.value = view.draft;
    el.setSelectionRange(el.value.length, el.value.length);
  }, [epoch]);
  useEffect(
    () =>
      bridge.listen((event, text) => {
        if (event !== 'insert') return;
        field.current?.focus();
        // As if typed, so that it can be undone and the draft follows.
        document.execCommand('insertText', false, text as string);
      }),
    [],
  );
  // A chat that comes up is one you are about to write in.
  useEffect(() => field.current?.focus(), [view.session]);
  const canSend = view.streaming || view.draft.trim() !== '' || view.attached.length > 0;
  const menu = (anchor: string) => () => send('chat.menu', { anchor });
  const { preset, context } = view;
  return (
    <div className="composer glass">
      {view.notice && (
        <p className="composer-notice">
          <Symbol name="exclamationmark.triangle" size={13} />
          {view.notice}
        </p>
      )}
      {(view.server || view.attached.length > 0) && (
        <div className="composer-chips">
          {view.server && (
            <span className="composer-server" title={t("Offers only %@'s tools", view.server)} aria-label={t('Addressed to %@', view.server)}>
              <Symbol name="wrench.and.screwdriver" size={12} />
            </span>
          )}
          {view.attached.map((a) => (
            <span key={a.id} className="composer-file">
              {a.preview ? <img src={a.preview} alt="" /> : <Symbol name={a.symbol} size={12} />}
              {shortened(a.name)}
              <button title={t('Remove %@', a.name)} aria-label={t('Remove %@', a.name)} onClick={() => send('chat.remove', { id: a.id })}>
                <Symbol name="xmark" size={9} weight={2.6} />
              </button>
            </span>
          ))}
        </div>
      )}
      <textarea
        ref={field}
        rows={1}
        defaultValue={view.draft}
        placeholder={t('Ask anything…')}
        aria-label={t('Message')}
        spellCheck={false}
        onInput={(e) => send('chat.draft', { text: e.currentTarget.value, epoch })}
        onKeyDown={(e) => {
          if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return;
          e.preventDefault();
          if (e.altKey) document.execCommand('insertText', false, '\n');
          else if (!e.repeat) void send('chat.send');
        }}
      />
      <div className="composer-row">
        <button data-menu="add" title={t('Attach files, search the web, choose tools')} aria-label={t('Add')} onClick={menu('add')}>
          <Symbol name="plus" size={16} />
        </button>
        {preset &&
          (preset.changes ? (
            <button className="composer-named" data-gives data-menu="preset" title={t('Start this chat from a preset')} onClick={menu('preset')}>
              <Symbol name={preset.symbol} size={14} />
              <span>{preset.title}</span>
              <Chevron />
            </button>
          ) : (
            <span className="composer-named" data-gives title={t("This chat's preset")}>
              <Symbol name={preset.symbol} size={14} />
              <span>{preset.title}</span>
            </span>
          ))}
        {view.searches && (
          <button className="composer-named composer-web" title={t('Web search is on; click to turn it off')} aria-label={t('Web search is on')} onClick={() => send('chat.searchOff')}>
            <Symbol name="globe" size={14} />
            <span>{t('Search')}</span>
          </button>
        )}
        <span className="spacer" />
        <button className="composer-named" data-gives data-menu="model" title={t("Switch this chat's model")} onClick={menu('model')}>
          <IconView icon={view.model.icon} points={14} />
          <span>{view.model.title}</span>
          <Chevron />
        </button>
        <button className="composer-named" data-menu="reasoning" disabled={!view.reasoning} title={view.reasoning ? t('Change reasoning effort') : t('This model has no reasoning setting')} onClick={menu('reasoning')}>
          <span>{view.reasoning ?? t('Reasoning')}</span>
          <Chevron />
        </button>
        <span className="composer-gauge" role="img" aria-label={`${t('Context')} ${percent(context.fill)}`} data-tint={tint(context.fill)} onPointerEnter={() => onContext(true)} onPointerLeave={() => onContext(false)}>
          <svg viewBox="0 0 14 14">
            <circle cx="7" cy="7" r="6" />
            <circle cx="7" cy="7" r="6" pathLength="100" strokeDasharray={`${Math.min(Math.max(context.fill, 0), 1) * 100} 200`} data-fill={context.fill > 0 || undefined} />
          </svg>
        </span>
        {view.dictation && <Microphone state={view.dictation} field={field} />}
        <button className="composer-send" disabled={!canSend} title={view.streaming ? t('Stop Response') : t('Send  ↵')} aria-label={view.streaming ? t('Stop Response') : t('Send')} onClick={() => send('chat.send')}>
          <Symbol name={view.streaming ? 'stop.fill' : 'arrow.up'} size={view.streaming ? 11 : 15} weight={3} />
        </button>
      </div>
    </div>
  );
}
/** A click starts it into this field, another click inserts the text. */
function Microphone({ state, field }: { state: Mic; field: RefObject<HTMLTextAreaElement | null> }) {
  const { phase, hasModel } = state;
  const isUp = Boolean(phase);
  useEffect(() => {
    if (!isUp) return;
    // The words have to fit those around the caret.
    const tell = () => {
      const el = field.current!;
      void send('chat.caret', { before: el.value.slice(Math.max(0, el.selectionStart - 512), el.selectionStart), after: el.value.slice(el.selectionEnd, el.selectionEnd + 64) });
    };
    tell();
    document.addEventListener('selectionchange', tell);
    return () => document.removeEventListener('selectionchange', tell);
  }, [isUp]);
  const help = !hasModel ? t('Download a dictation model in Settings') : !phase ? t('Dictate') : phase === 'transcribing' ? t('Transcribing…') : t('Stop and insert the text  ↵');
  return (
    <button className="composer-microphone" data-phase={phase} disabled={phase === 'transcribing'} title={help} aria-label={phase ? t('Stop Dictating') : t('Dictate')} onMouseDown={(e) => e.preventDefault()} onClick={() => send('chat.dictate')}>
      <Symbol name={phase === 'transcribing' ? 'progress.indicator' : phase ? 'waveform' : 'mic'} size={16} />
    </button>
  );
}
const Chevron = () => (
  <i>
    <Symbol name="chevron.down" size={10} weight={2.6} />
  </i>
);
