/**
 * Lo mismo que `schemas.ts`, para el asistente, la nota semanal y «Conectar con GitHub». Sus códigos de error van aparte
 * de `errorCodeSchema`.
 */
import { z } from 'zod/mini';
import type { AiModel } from '../bindings/AiModel';
import type { AiPreview } from '../bindings/AiPreview';
import type { AiUpdate } from '../bindings/AiUpdate';
import type { Assistant } from '../bindings/Assistant';
import type { DeviceCode } from '../bindings/DeviceCode';
import type { FeatureError } from '../bindings/FeatureError';
import type { GitHubInstallation } from '../bindings/GitHubInstallation';
import type { NoteSettings } from '../bindings/NoteSettings';
import type { RepoSharing } from '../bindings/RepoSharing';
import type { WrittenNote } from '../bindings/WrittenNote';
import type { GitHubApp } from '../bindings/GitHubApp';
import { contract, errorCodeSchema } from './schemas';

export const featureErrorCodeSchema = z.enum([
  'aiDisabled',
  'aiNotConfigured',
  'aiNoKey',
  'aiKeyRejected',
  'aiForbidden',
  'aiRejected',
  'aiQuota',
  'aiModelNotFound',
  'aiContextTooLarge',
  'aiBudgetReached',
  'aiNetwork',
  'aiServer',
  'aiInvalidResponse',
  'aiPreviewRequired',
  'aiStale',
  'aiInvalid',
  'noteNotConfigured',
  'noteFolder',
  'noteUnsafe',
  'noteMarks',
  'noteIo',
  'githubAppNotConfigured',
  'githubAppRejected',
  'githubAppExpired',
  'githubAppDenied',
  'githubAppCancelled',
]);

export const featureErrorSchema = contract<FeatureError>()(
  z.object({ code: z.union([errorCodeSchema, featureErrorCodeSchema]) }),
);

const provider = z.enum(['anthropic', 'openai']);
const count = z.number();
const optional = z.nullable(z.number());

export const assistantSchema = contract<Assistant>()(
  z.object({
    enabled: z.boolean(),
    provider,
    baseUrl: z.string(),
    model: z.string(),
    host: z.nullable(z.string()),
    origin: z.nullable(z.string()),
    local: z.boolean(),
    hasKey: z.boolean(),
    maxOutputTokens: count,
    dailyTokenLimit: count,
    monthlyTokenLimit: count,
    inputPrice: optional,
    outputPrice: optional,
    dayTokens: count,
    monthTokens: count,
  }),
);

export const aiModelsSchema = contract<AiModel[]>()(
  z.array(z.object({ id: z.string(), name: z.string(), contextTokens: optional })),
);

export const repoSharingSchema = contract<RepoSharing[]>()(
  z.array(
    z.object({
      repoId: z.string(),
      owner: z.string(),
      name: z.string(),
      visibility: z.enum(['public', 'private', 'internal']),
      sensitive: z.boolean(),
      included: z.boolean(),
    }),
  ),
);

export const aiPreviewSchema = contract<AiPreview>()(
  z.object({
    id: count,
    provider,
    host: z.string(),
    url: z.string(),
    model: z.string(),
    system: z.string(),
    messages: z.array(z.object({ assistant: z.boolean(), text: z.string() })),
    body: z.string(),
    estimatedInputTokens: count,
    maxOutputTokens: count,
    estimatedCost: optional,
    firstTime: z.boolean(),
    included: z.array(z.string()),
    omitted: z.array(z.string()),
  }),
);

export const aiStopSchema = z.enum(['complete', 'truncated', 'refused', 'stopped']);

export const aiUpdateSchema = contract<AiUpdate>()(
  z.discriminatedUnion('kind', [
    z.object({ kind: z.literal('delta'), text: z.string() }),
    z.object({
      kind: z.literal('done'),
      stop: aiStopSchema,
      inputTokens: optional,
      outputTokens: optional,
    }),
  ]),
);

export const noteSettingsSchema = contract<NoteSettings>()(
  z.object({ automatic: z.boolean(), folder: z.string(), hidePrivateNames: z.boolean() }),
);

export const writtenNoteSchema = contract<WrittenNote>()(
  z.object({ path: z.string(), week: z.string() }),
);

export const githubAppSchema = contract<GitHubApp>()(
  z.object({
    configured: z.boolean(),
    session: z.enum(['none', 'active', 'expired']),
    installUrl: z.nullable(z.string()),
  }),
);

export const deviceCodeSchema = contract<DeviceCode>()(
  z.object({ userCode: z.string(), verificationUri: z.string(), expiresIn: count }),
);

export const githubInstallationsSchema = contract<GitHubInstallation[]>()(
  z.array(
    z.object({
      owner: z.string(),
      ownerType: z.enum(['user', 'organization']),
      allRepositories: z.boolean(),
      suspended: z.boolean(),
      repos: z.array(z.string()),
    }),
  ),
);
