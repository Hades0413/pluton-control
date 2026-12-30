/**
 * Las preguntas al asistente y sus respuestas, solo en memoria. Cada envío nace de una acción de la persona: nada se
 * reenvía solo, y si la petición preparada deja de valer se prepara otra y se vuelve a enseñar.
 */
import type { AiPreview } from '../../bindings/AiPreview';
import type { AiStop } from '../../bindings/AiStop';
import type { AiSubject } from '../../bindings/AiSubject';
import type { AiUpdate } from '../../bindings/AiUpdate';
import { CHAT_HELD, type SessionStore } from '../../app/session';
import { errorCode, type Transport, type TransportErrorCode } from '../../transport/transport';

/** La conversación de la pantalla «Asistente». Lo demás son explicaciones sueltas, una por elemento. */
export const CHAT = 'chat';

/** Cada cuánto se enseña lo que va llegando: se lee igual de seguido y se pinta diez veces por segundo como mucho. */
const TOGETHER_MS = 100;

export type Phase = 'preparing' | 'preview' | 'sending' | 'streaming' | 'done' | 'failed';

export interface Request {
  scope: string;
  subject: AiSubject;
  /** `null`: la pregunta de siempre para ese asunto. */
  question: string | null;
  /** A dónde iría, para saber si la conversación sigue siendo la misma. */
  origin: string | null;
  /** Ver la vista previa aunque no sea obligatoria. */
  inspect: boolean;
}

export interface Turn extends Request {
  id: number;
  followUp: boolean;
  /** Por qué lo anterior de la pantalla ya no va con esta pregunta. */
  fresh: 'provider' | 'restart' | null;
  phase: Phase;
  preview: AiPreview | null;
  /** La vista previa es otra: la primera se quedó anticuada. */
  stale: boolean;
  answer: string;
  stop: AiStop | null;
  error: TransportErrorCode | null;
}

const ACTIVE: readonly Phase[] = ['preparing', 'preview', 'sending', 'streaming'];
export const isActive = (turn: Turn) => ACTIVE.includes(turn.phase);

export class ChatStore {
  readonly #transport: Transport;
  readonly #listeners = new Set<() => void>();
  #turns: readonly Turn[] = [];
  #last = 0;
  /** A quién pertenece la conversación que recuerda el núcleo, y con qué destino. */
  #held: { scope: string; origin: string | null } | null = null;
  /** El envío en marcha: se espera antes de preparar otro, para que no se apunte en la conversación nueva. */
  #running: Promise<void> = Promise.resolve();

  constructor(transport: Transport) {
    this.#transport = transport;
  }

  subscribe = (listener: () => void) => {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  };

  turns = () => this.#turns;

  #find(id: number): Turn | undefined {
    return this.#turns.find((turn) => turn.id === id);
  }

  #emit(turns: readonly Turn[]): void {
    this.#turns = turns;
    this.#listeners.forEach((listener) => listener());
  }

  #patch(id: number, change: Partial<Turn>): void {
    this.#emit(this.#turns.map((turn) => (turn.id === id ? { ...turn, ...change } : turn)));
  }

  #remove(id: number): void {
    this.#emit(this.#turns.filter((turn) => turn.id !== id));
  }

  async ask(request: Request): Promise<void> {
    this.#interrupt();
    const { scope, origin } = request;
    const earlier = this.#turns.filter((turn) => turn.scope === scope && turn.answer !== '');
    const followUp =
      scope === CHAT &&
      this.#held?.scope === CHAT &&
      this.#held.origin === origin &&
      earlier.length > 0;
    let fresh: Turn['fresh'] = null;
    if (scope === CHAT && !followUp && earlier.length > 0) {
      fresh = earlier.some((turn) => turn.origin !== origin) ? 'provider' : 'restart';
    }
    const id = (this.#last += 1);
    const turn: Turn = {
      ...request,
      id,
      followUp,
      fresh,
      phase: 'preparing',
      preview: null,
      stale: false,
      answer: '',
      stop: null,
      error: null,
    };
    // De un elemento solo interesa la última explicación.
    const kept = scope === CHAT ? this.#turns : this.#turns.filter((each) => each.scope !== scope);
    this.#emit([...kept, turn]);
    await this.#running;
    const preview = await this.#prepare(id);
    if (!preview) {
      return;
    }
    if (preview.firstTime || request.inspect) {
      this.#patch(id, { phase: 'preview', preview });
    } else {
      this.#patch(id, { preview });
      this.send(id, false);
    }
  }

  /** `null` si falló o si ya no interesa. */
  async #prepare(id: number): Promise<AiPreview | null> {
    const turn = this.#find(id);
    if (!turn) {
      return null;
    }
    try {
      const preview = await this.#transport.prepareAi(turn.subject, turn.question, turn.followUp);
      // Al preparar sin seguimiento, el núcleo olvida lo anterior aunque luego no se envíe.
      this.#held = { scope: turn.scope, origin: turn.origin };
      return this.#find(id) ? preview : null;
    } catch (error) {
      if (this.#find(id)) {
        this.#patch(id, { phase: 'failed', error: errorCode(error) });
      }
      return null;
    }
  }

  /** `accepted`: la persona ha visto la vista previa. */
  send(id: number, accepted: boolean): void {
    const turn = this.#find(id);
    if (!turn?.preview || (turn.phase !== 'preview' && turn.phase !== 'preparing')) {
      return;
    }
    this.#patch(id, { phase: 'sending', answer: '', stop: null, error: null });

    // El texto llega a trozos más deprisa que la pantalla: se junta. A 60 por segundo, sin gráfica, ocuparía un
    // núcleo entero mientras llega.
    let text = '';
    let timer = 0;
    const flush = () => {
      // Sin nada pendiente no se toca: la respuesta ya puede estar terminada.
      if (timer === 0) {
        return;
      }
      window.clearTimeout(timer);
      timer = 0;
      if (this.#find(id)) {
        this.#patch(id, { answer: text, phase: 'streaming' });
      }
    };
    const receive = (update: AiUpdate) => {
      if (update.kind === 'delta') {
        text += update.text;
        timer ||= window.setTimeout(flush, TOGETHER_MS);
      } else {
        flush();
        this.#patch(id, { phase: 'done', stop: update.stop });
      }
    };

    this.#running = this.#transport.sendAi(turn.preview.id, accepted, receive).then(
      () => {
        flush();
        const ended = this.#find(id);
        if (ended && ended.phase !== 'done') {
          this.#patch(id, { phase: 'done', stop: 'stopped' });
        }
      },
      (error: unknown) => {
        flush();
        const code = errorCode(error);
        if (!this.#find(id)) {
          return;
        }
        if (code === 'aiPreviewRequired') {
          this.#patch(id, { phase: 'preview' });
        } else if (code === 'aiStale' && text === '') {
          this.#patch(id, { phase: 'preparing', stale: true });
          void this.#again(id);
        } else {
          this.#patch(id, { phase: 'failed', error: code });
        }
      },
    );
  }

  /** Otra vista previa tras quedarse anticuada: se enseña y espera a la persona. */
  async #again(id: number): Promise<void> {
    const preview = await this.#prepare(id);
    if (preview) {
      this.#patch(id, { phase: 'preview', preview });
    }
  }

  /** Lo no enviado se descarta; lo que se está contestando se detiene y conserva lo recibido. */
  stop(id: number): void {
    const turn = this.#find(id);
    if (!turn || !isActive(turn)) {
      return;
    }
    if (turn.phase === 'preparing' || turn.phase === 'preview') {
      this.#remove(id);
    } else {
      this.#transport.stopAi().catch((error: unknown) => {
        this.#patch(id, { error: errorCode(error) });
      });
    }
  }

  #interrupt(): void {
    this.#turns.filter(isActive).forEach((turn) => this.stop(turn.id));
  }

  /** Quien enseñaba `scope` deja de verse: no se sigue gastando sin nadie mirando. */
  leave(scope: string): void {
    this.#turns
      .filter((turn) => turn.scope === scope && isActive(turn))
      .forEach((turn) => this.stop(turn.id));
  }

  /** Borra la conversación aquí y en el núcleo. */
  async reset(): Promise<void> {
    this.#interrupt();
    this.#held = null;
    this.#emit([]);
    await this.#running;
    await this.#transport.resetAi();
  }
}

const stores = new WeakMap<SessionStore, ChatStore>();

/** Una por ventana: la conversación sigue ahí al volver a la pantalla. */
export function chatOf(session: SessionStore, transport: Transport): ChatStore {
  let store = stores.get(session);
  if (!store) {
    const chat = new ChatStore(transport);
    stores.set(session, chat);
    // Con algo preguntado, la ventana oculta no se suelta: la conversación solo está aquí.
    chat.subscribe(() => {
      const held = chat.turns().length > 0;
      if (session.has(CHAT_HELD) !== held) {
        if (held) {
          session.set(CHAT_HELD, true);
        } else {
          session.forget(CHAT_HELD);
        }
      }
    });
    store = chat;
  }
  return store;
}
