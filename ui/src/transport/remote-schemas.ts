/** Lo mismo que `schemas.ts`, para las acciones en GitHub. */
import { z } from 'zod/mini';
import type { RemoteDone } from '../bindings/RemoteDone';
import type { RemoteEntry } from '../bindings/RemoteEntry';
import type { RemotePowers } from '../bindings/RemotePowers';
import { contract } from './schemas';

export { connectedAccountSchema } from './schemas';

export const powersSchema = contract<RemotePowers>()(
  z.object({
    token: z.enum(['yes', 'no', 'unknown']),
    push: z.boolean(),
    methods: z.array(z.enum(['merge', 'squash', 'rebase'])),
    labelLocked: z.boolean(),
  }),
);

export const doneSchema = contract<RemoteDone>()(z.object({ created: z.nullable(z.number()) }));

export const historySchema = contract<RemoteEntry[]>()(
  z.array(
    z.object({
      id: z.string(),
      at: z.number(),
      owner: z.string(),
      repo: z.string(),
      kind: z.enum([
        'merge',
        'approve',
        'requestChanges',
        'comment',
        'close',
        'reopen',
        'create',
        'rerun',
        'cancel',
      ]),
      target: z.nullable(z.string()),
      outcome: z.enum(['uncertain', 'done', 'refused', 'notSent']),
    }),
  ),
);

export const ownersSchema = z.array(z.string());
