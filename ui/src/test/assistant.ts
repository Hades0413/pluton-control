/** Datos ficticios del asistente para las pruebas. */
import type { AiPreview } from '../bindings/AiPreview';
import type { Assistant } from '../bindings/Assistant';

export const readyAssistant: Assistant = {
  enabled: true,
  provider: 'anthropic',
  baseUrl: '',
  model: 'example-model',
  host: 'api.anthropic.com',
  origin: 'https://api.anthropic.com',
  local: false,
  hasKey: true,
  maxOutputTokens: 4096,
  dailyTokenLimit: 200_000,
  monthlyTokenLimit: 2_000_000,
  inputPrice: 3_000_000,
  outputPrice: 15_000_000,
  dayTokens: 1_200,
  monthTokens: 48_000,
};

export const preview: AiPreview = {
  id: 7,
  provider: 'anthropic',
  host: 'api.anthropic.com',
  url: 'https://api.anthropic.com/v1/messages',
  model: 'example-model',
  system: 'Eres el asistente de solo lectura.',
  messages: [{ assistant: false, text: '<datos>\nrepositorio: example-org/beta\n</datos>' }],
  body: '{"model":"example-model","stream":true}',
  estimatedInputTokens: 900,
  maxOutputTokens: 4096,
  estimatedCost: 64_140,
  firstTime: true,
  included: ['example-org/beta'],
  omitted: ['example-org/private-thing'],
};
