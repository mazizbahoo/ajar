import { useChat } from './model';
import { EmptyChat, Transcript } from './Transcript';

/** Quick AI's chat, or one of before beside the list of them. */
export default function PaletteChat({ on, id, empty, scale }: { on: 'quick' | 'history'; id?: string; empty?: { message: string | null } | null; scale: number }) {
  const chat = useChat(on);
  if (on === 'quick') {
    if (empty) return <EmptyChat message={empty.message} />;
    return chat ? <Transcript key={chat.session} chat={chat} surface="palette" scale={scale} /> : null;
  }
  return (
    <div className="chat-beside">
      {chat?.session === id ? <Transcript key={id} chat={chat!} surface="palette" scale={scale} /> : <div className="chat-empty"><i className="spinner" /></div>}
    </div>
  );
}
