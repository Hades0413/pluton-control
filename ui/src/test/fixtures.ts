/** Las respuestas reales del núcleo (las genera y comprueba `cargo test -p pluton-desktop`), con datos ficticios. */
import {
  accountsReportSchema,
  appInfoSchema,
  appStatusSchema,
  ciReportSchema,
  connectedAccountSchema,
  dataStatusSchema,
  fontsSchema,
  reposReportSchema,
  runUpdateSchema,
  settingsSchema,
  stepLogSchema,
  todayReportSchema,
} from '../transport/schemas';
import type { FakeData } from '../transport/fake';
import contract from '../transport/fixtures/contract.json';

export const calls: { command: string; args: object; response?: unknown; error?: unknown }[] =
  contract.calls;
export const runUpdates: unknown[] = contract.runUpdates;

function response(command: string): unknown {
  const found = calls.find((call) => call.command === command && !('error' in call));
  if (!found) {
    throw new Error(`no fixture for ${command}`);
  }
  return found.response;
}

/** Una copia nueva: cada prueba puede cambiarla. */
export function fakeData(): FakeData {
  return {
    appInfo: appInfoSchema.parse(response('app_info')),
    appStatus: appStatusSchema.parse(response('get_app_status')),
    today: todayReportSchema.parse(response('get_today')),
    repos: reposReportSchema.parse(response('list_repos')),
    ci: ciReportSchema.parse(response('get_ci')),
    dataStatus: dataStatusSchema.parse(response('get_data_status')),
    accounts: accountsReportSchema.parse(response('list_accounts')),
    connected: connectedAccountSchema.parse(response('connect_account')),
    stepLog: stepLogSchema.parse(response('read_step_log')),
    runUpdates: runUpdates.map((update) => runUpdateSchema.parse(update)),
    settings: settingsSchema.parse(response('get_settings')),
    fonts: fontsSchema.parse(response('list_fonts')),
  };
}
