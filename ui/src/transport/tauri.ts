import { invoke } from '@tauri-apps/api/core';
import { z } from 'zod';
import type { AppInfo } from '../bindings/AppInfo';
import type { Transport } from './transport';

const appInfoSchema = z.object({
  name: z.string(),
  version: z.string(),
}) satisfies z.ZodType<AppInfo>;

export const tauriTransport: Transport = {
  appInfo: async () => appInfoSchema.parse(await invoke('app_info')),
};
