import { useSyncExternalStore } from 'react';
import { useSession } from '../../app/session';
import { useTransport } from '../../transport/transport';
import { chatOf, type ChatStore, type Turn } from './chat';

export function useChat(): [ChatStore, readonly Turn[]] {
  const store = chatOf(useSession(), useTransport());
  return [store, useSyncExternalStore(store.subscribe, store.turns)];
}
