import { useState } from 'react';
import { useRefreshCore, useStoreSettings } from '../../app/queries';
import type { PreferenceChange } from '../../bindings/PreferenceChange';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';

/** Guarda preferencias del asistente o de la nota, que no viajan con los ajustes: hay que volver a pedirlas. */
export function useSave(section: 'assistant' | 'note') {
  const transport = useTransport();
  const store = useStoreSettings();
  const refresh = useRefreshCore();
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);

  const save = async (...changes: PreferenceChange[]): Promise<boolean> => {
    setSaving(true);
    setSaved(false);
    setFailure(null);
    try {
      for (const change of changes) {
        store(await transport.setPreference(change));
      }
      setSaved(true);
      return true;
    } catch (error) {
      setFailure(errorCode(error));
      return false;
    } finally {
      await refresh(section);
      setSaving(false);
    }
  };
  return { save, saving, saved, failure };
}
